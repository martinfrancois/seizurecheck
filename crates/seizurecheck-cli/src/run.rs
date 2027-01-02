//! The check of one file, from its path to the results of every selected rule set, the report and
//! the still frames, or the reason there is no verdict.
//!
//! Why these steps are in a library, and what stays in the command:
//! `docs/adr/0582-one-library-function-checks-a-file.md`.

use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use seizurecheck_core::analysis::{
    Analysis, AnalysisError, FrameTime, NotChecked, Offered, not_checked, unchecked_field_order,
};
use seizurecheck_core::analysis::{ParallelAnalyzer, ParallelOptions, SharedPatternScans};
use seizurecheck_core::frame::{FieldOrder, Frame, Timestamp};
use seizurecheck_core::rule_set::{Interval, RuleSet, RuleSetId};
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_decode::{
    DecodeError, DisplayMatrix, Notes, Options, OtherShapes, PictureSize, Presentation,
    PresentationDecodeError, PresentationState, PresentedVideo, VideoFile, VideoInfo,
};
use seizurecheck_report::{self as report, Mark, Report, ReportError, Verdict};

use crate::colours;
use crate::decoder;
use crate::displays;
use crate::fingerprint::{Input, PendingUnchanged, unchanged};
use crate::mapping::{self, Clock, Entry};
use crate::marks;
use crate::memory;
use crate::no_verdict::{EXIT_FAIL, EXIT_PASS, NoVerdict, with_causes};
use crate::setting_names::SettingNames;
use crate::shapes::{self, Frames, NoFrames};
use crate::steps::{Progress, Silent};
use crate::stills::{self, EncodedStill, KeptFrame, Wanted};
use crate::time_range::{self, Asked, RequestedRange};
use crate::waiting::WaitingPictures;

/// What to check a file against, and what the check may use. A caller starts from
/// [`CheckOptions::default`] and sets what differs, so a later option changes no other code.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CheckOptions {
    /// The rule sets, at least one and each once. The report lists them in this order. An id stands
    /// for the limits of its standard, so a caller can't change a limit and keep the name.
    pub rule_sets: Vec<RuleSetId>,
    /// How the video is seen.
    pub viewing_condition: ViewingCondition,
    /// The part of the file to check.
    pub time_range: RequestedRange,
    /// How many threads analyse each frame. The results are the same on any number.
    pub threads: NonZeroUsize,
    /// The bytes the analysis may hold, or `None` for what the system has available.
    pub memory: Option<u64>,
    /// Whether the still frames and the marked pictures of an HTML report are kept. Without them
    /// the check is faster where failures would need a second pass over the file, and
    /// [`Checked::html`] gives a report without pictures. The still frames wait in an
    /// unnamed temporary file until the [`Checked`] and its [`HtmlWriter`]s are dropped. They wait in
    /// memory when there are few of them, no folder takes the file, or the disk has no room. When the
    /// memory has no room either, the report has no still frames. The marked pictures always wait in
    /// memory.
    pub pictures: bool,
    /// Whether the report shows where in the picture each rule set found flashing. Without the maps
    /// the check needs a little less time and memory. They change no verdict.
    pub flash_maps: bool,
    /// What the user knows the settings by, for messages that ask for another one.
    #[doc(hidden)]
    pub names: SettingNames,
    /// The folder of the HTML report, where its pictures wait in a temporary file until it is
    /// written, outside the memory and outside a `/tmp` that is memory.
    #[doc(hidden)]
    pub picture_cache_dir: Option<PathBuf>,
    /// Tells the program's allocator whether to give freed memory back to the system at once. The
    /// check calls it with `false` for a first pass that a replay of the patterns follows, and with
    /// `true` for the rest of that analysis and for one in one pass. When the analysis ends, also
    /// early, it calls it with `false`. It is for a program that picked its allocator and checks one
    /// file at a time. Without it the check changes no setting of mimalloc.
    #[doc(hidden)]
    pub give_back_at_once: Option<fn(bool)>,
}

impl Default for CheckOptions {
    /// The whole file against every rule set under the default viewing condition, with pictures.
    ///
    /// One thread analyses the frames, as only the caller knows what else runs on the machine. The
    /// command takes one per processor, which
    /// [`available_parallelism`](std::thread::available_parallelism) gives, and is faster on a
    /// large video. The results are the same.
    fn default() -> Self {
        Self {
            rule_sets: mapping::offered_rule_sets()
                .iter()
                .map(|rule_set| rule_set.id)
                .collect(),
            viewing_condition: ViewingCondition::Default,
            time_range: RequestedRange::default(),
            threads: NonZeroUsize::MIN,
            memory: None,
            pictures: true,
            flash_maps: true,
            names: SettingNames::default(),
            picture_cache_dir: None,
            give_back_at_once: None,
        }
    }
}

/// A file that was checked in full: what each rule set found.
#[derive(Debug, Clone)]
pub struct Checked {
    /// The report, which holds the verdict of each rule set.
    pub report: Report,
    /// What a reader must know about the file besides the report, such as other video streams, a
    /// sentence each.
    pub notices: Vec<String>,
    stills: Vec<EncodedStill>,
    marks: Vec<Mark>,
    map_frame: Option<report::MapFrame>,
    waiting: WaitingPictures,
    /// Whether the report shows any still frame when nothing keeps it from that.
    wants_stills: bool,
    /// The bytes the process may hold in all, or `None` when nobody could say.
    most_memory: Option<u64>,
    shared_pattern_scans: SharedPatternScans,
    frames_read_from_memory: u64,
    /// See [`marks::LateCount::frames`].
    frames_counted_beside_the_report: Arc<AtomicU64>,
    /// How many threads may write the HTML report.
    threads: NonZeroUsize,
}

/// Writes an HTML report into any writer.
pub type HtmlWriter = Box<dyn Fn(&mut dyn io::Write) -> io::Result<()> + Send + Sync>;

impl Checked {
    /// The exit code of a run with these results: 0 when every rule set passes, 1 when at least one
    /// fails.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        if self
            .report
            .rule_sets()
            .iter()
            .any(|result| result.verdict == Verdict::Fail)
        {
            EXIT_FAIL
        } else {
            EXIT_PASS
        }
    }

    /// The report as one HTML file, with the pictures the check kept. Once the still frames were
    /// given up it has none.
    ///
    /// # Errors
    ///
    /// Returns a [`ReportError`] when a picture contradicts the report, which is a mistake in
    /// seizurecheck.
    pub fn html(&self) -> Result<HtmlWriter, ReportError> {
        let stills = if self.waiting.gave_up() {
            &[]
        } else {
            self.stills.as_slice()
        };
        self.report.html_writer_with_still_data(
            stills.iter().map(|still| {
                (
                    still.rule_set.as_str(),
                    still.failure,
                    still.time,
                    still.width,
                    still.height,
                    still.outline,
                    still.data.clone(),
                )
            }),
            &self.marks,
            self.map_frame.as_ref(),
            self.threads,
        )
    }

    /// How far the scans that serve two rule sets at once got in reading fewer lines. The report
    /// does not have it, as it depends on the threads and the memory of the run and the results do not.
    #[doc(hidden)]
    #[must_use]
    pub fn shared_pattern_scans(&self) -> SharedPatternScans {
        self.shared_pattern_scans
    }

    /// How many frames the detailed pattern reading took from the latest frames in memory. The
    /// report does not have it either.
    #[doc(hidden)]
    #[must_use]
    pub fn frames_read_from_memory(&self) -> u64 {
        self.frames_read_from_memory
    }

    /// How many frames were counted a second time while a report could be written already, and not by
    /// a count that was begun before the analysis ended. The report does not have it either.
    #[doc(hidden)]
    #[must_use]
    pub fn frames_counted_beside_the_report(&self) -> u64 {
        self.wait_for_the_marks();
        self.frames_counted_beside_the_report
            .load(Ordering::Relaxed)
    }

    fn wait_for_the_marks(&self) {
        for mark in &self.marks {
            let _ = mark.picture.wait();
        }
    }

    /// Moves the still frames from the disk into memory, for a report that could not be written, and
    /// says whether that gave room back. When the memory has no room for them, they stay where they
    /// are. Ask for [`Self::html`] again afterwards.
    #[doc(hidden)]
    #[must_use]
    pub fn move_pictures_into_memory(&self) -> bool {
        // What they are counted with takes memory too.
        self.wait_for_the_marks();
        self.waiting
            .move_into_memory(memory::left(self.most_memory))
    }

    /// The same, but still frames the memory has no room for are given up, and later reports have
    /// none. Says whether they took room on the disk.
    #[doc(hidden)]
    #[must_use]
    pub fn take_pictures_off_the_disk(&self) -> bool {
        self.wait_for_the_marks();
        self.waiting.leave_the_disk(memory::left(self.most_memory))
    }

    /// Frees the room and the memory of the still frames, once every report is written.
    #[doc(hidden)]
    pub fn give_up_pictures(&self) {
        self.waiting.give_up();
    }

    /// Whether a report written now lacks still frames it should have.
    #[doc(hidden)]
    #[must_use]
    pub fn lacks_pictures(&self) -> bool {
        self.wants_stills && self.waiting.gave_up()
    }

    /// Lets the process hold `bytes` in all from now on, for a test without room in memory.
    #[doc(hidden)]
    pub fn hold_at_most(&mut self, bytes: u64) {
        self.most_memory = Some(bytes);
    }

    /// Keeps a picture of `bytes` bytes and drops it again, as one that no failure needs in the end,
    /// for a test with a gap in the file of the pictures.
    #[doc(hidden)]
    pub fn drop_a_picture(&self, bytes: usize) {
        drop(self.waiting.keep(&vec![0; bytes], || ()));
    }
}

/// A check of one file: [`CheckOptions`] with the file, and with the time range apart from the
/// positions that only the open file turns into one.
#[derive(Debug, Clone)]
struct Check {
    file: PathBuf,
    rule_sets: Vec<RuleSet>,
    viewing_condition: ViewingCondition,
    /// The part of the file to check, or `None` for the whole file and, until the file is open, for
    /// [`Self::positions`].
    time_range: Option<TimeRange>,
    positions: Option<time_range::Positions>,
    /// What the analysis reads around the time range, or `None` for the margins that
    /// [`Self::rule_sets`] need.
    margins: Option<Margins>,
    threads: NonZeroUsize,
    memory: Option<u64>,
    /// The bytes the process may hold in all: `memory`, and no more than the system had before the
    /// file was read. [`measure`] asks for it.
    most_memory: Option<u64>,
    pictures: bool,
    flash_maps: bool,
    names: SettingNames,
    picture_cache_dir: Option<PathBuf>,
    give_back_at_once: Option<fn(bool)>,
}

impl Check {
    fn new(file: &Path, options: &CheckOptions) -> Self {
        let (time_range, positions) = match options.time_range.0 {
            Asked::WholeFile => (None, None),
            Asked::Range(range) => (Some(range), None),
            Asked::Positions(positions) => (None, Some(positions)),
        };
        Self {
            file: file.to_path_buf(),
            rule_sets: options.rule_sets.iter().map(|&id| rule_set(id)).collect(),
            viewing_condition: options.viewing_condition,
            time_range,
            positions,
            margins: None,
            threads: options.threads,
            memory: options.memory,
            most_memory: options.memory,
            pictures: options.pictures,
            flash_maps: options.flash_maps,
            names: options.names,
            picture_cache_dir: options.picture_cache_dir.clone(),
            give_back_at_once: options.give_back_at_once,
        }
    }

    /// The time range with the margins the analysis reads around it.
    fn limited(&self) -> Option<(TimeRange, Margins)> {
        self.time_range.map(|range| (range, self.margins()))
    }

    fn margins(&self) -> Margins {
        self.margins
            .unwrap_or_else(|| Margins::for_rule_sets(&self.rule_sets))
    }

    /// The same check under `rule_sets`, some of its own, that reads the same frames.
    fn of_the_same_frames(&self, rule_sets: Vec<RuleSet>) -> Self {
        Self {
            rule_sets,
            margins: Some(self.margins()),
            ..self.clone()
        }
    }
}

/// The most frames the decoding thread is ahead of the thread that offers them to the analysis.
/// `docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md` records
/// the decoding thread.
const FRAMES_AHEAD_DEFAULT: usize = 8;

/// The most bytes the queue of decoded frames takes unless a single frame is larger: eight frames
/// of 4096 by 2160 pixels. The decoder holds one more finished frame while the queue is full. An 8K
/// animated image on one thread filled the queue with 1.6 GB, more than the memory estimate left
/// room for then. Why:
/// `docs/adr/0573-the-frames-decoded-ahead-are-limited-in-bytes.md`.
const BYTES_AHEAD_DEFAULT: u64 = 8 * 4096 * 2160 * MOST_BYTES_PER_DECODED_PIXEL;

/// The bytes per pixel of the largest decoded frames: three components of 16 bits.
const MOST_BYTES_PER_DECODED_PIXEL: u64 = 6;

/// The frames that can wait for the analysis of the parallel pass where memory is short.
const PARALLEL_QUEUE_DEFAULT: usize = 16;

/// The frames that can wait for the analysis of the parallel pass otherwise: one batch of 20 and a
/// few more. Where the decoder is the faster of the two, this queue is always full, so a longer one
/// only holds more frames. Why:
/// `docs/adr/0684-the-queues-of-the-first-pass-hold-one-batch.md`.
const PARALLEL_QUEUE_LARGE: usize = 24;

/// The frames decoded ahead in the small parallel pass, the frames that wait for its analysis and
/// the most it analyses together. Why:
/// `docs/adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md`.
const SMALL_PASS_FRAMES: usize = 4;

/// The frames that can wait for their pattern bounds in the small parallel pass.
const SMALL_PASS_PATTERN_QUEUE: usize = 8;

/// The threads that hold patterns against bounds in the small parallel pass. More help while the
/// analysis has to wait for them.
const SMALL_PASS_PATTERN_WORKERS: usize = 2;

/// The bytes per pixel the small parallel pass may hold above one pass.
const SMALL_PASS_PER_PIXEL: u64 = 175;

/// Lookahead frame buffer for parallel replay stretch readers when multiple readers run
/// concurrently (few, so that the memory of the replay stays bounded).
const REPLAY_FRAMES_AHEAD: usize = 8;

/// From how many threads on the HTML report is written while the marked pixels are still counted. With
/// fewer, the count alone keeps them busy. Why:
/// `docs/adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md`.
const WRITE_BESIDE_THE_MARKS: usize = 4;

/// How the decoder reads the file, the same in both passes.
fn decoder_options() -> Options {
    Options::default()
}

/// What limits the analysis when the user states no `--memory`: what the system had `at_start`.
fn system_allowance(check: &Check, at_start: Option<u64>) -> Option<u64> {
    at_start.filter(|_| check.memory.is_none())
}

/// Checks `file` and gives the results with the reports still to write, or why there is no verdict.
///
/// At least one rule set must be selected, and none twice.
///
/// Each rule that decides whether a file gets a verdict is applied here: a file the decoder
/// can't read to the end, a picture that a player crops or turns in a way the analysis can't follow,
/// a still image, a time range the file does not have, too little memory, and a file that changed
/// while it was read. Warnings are dropped; [`check_with`] gives them.
///
/// # Errors
///
/// A [`NoVerdict`] that says why the file could not be checked in full, and in
/// [`NoVerdict::refuses_the_file`] whether that is for its content. It names the file, unless the
/// selection of rule sets can't be used.
///
/// # Panics
///
/// When a mistake in seizurecheck stops the check in a way it does not return as a [`NoVerdict`]. The
/// command then exits with 3 and gives no verdict.
pub fn check(file: &Path, options: &CheckOptions) -> Result<Checked, NoVerdict> {
    check_with(file, options, &Silent, |checked| checked)
}

/// Checks `file` as [`check`] does, tells `progress` how far the check is, and gives what `then`
/// makes of the results.
///
/// `then` runs while the file is read one last time, to see that it is still the file that was
/// checked. A caller that writes reports can build them in that time. When the file changed, what
/// `then` made is dropped and there is no verdict, so `then` must show the results to nobody.
///
/// # Errors
///
/// Those of [`check`].
///
/// # Panics
///
/// As [`check`] does, and when `progress` or `then` panics.
pub fn check_with<T>(
    file: &Path,
    options: &CheckOptions,
    progress: &dyn Progress,
    then: impl FnOnce(Checked) -> T,
) -> Result<T, NoVerdict> {
    memory::configure_allocator();
    let check = Check::new(file, options);
    refuse_unusable_rule_sets(&check.rule_sets)?;
    let (checked, unchanged) = measure(&check, progress, memory::available)?;
    let made = then(checked);
    unchanged.finish()?;
    Ok(made)
}

/// The rule set `id` names, with the limits of its standard.
fn rule_set(id: RuleSetId) -> RuleSet {
    mapping::offered_rule_sets()
        .into_iter()
        .find(|rule_set| rule_set.id == id)
        .expect("every id names a rule set of the core")
}

/// Without this, a file checked against nothing would have no failure and count as a pass. A rule
/// set that appears twice is refused by the report too, but only after the whole analysis.
fn refuse_unusable_rule_sets(rule_sets: &[RuleSet]) -> Result<(), NoVerdict> {
    if rule_sets.is_empty() {
        return Err(NoVerdict::before_checking("no rule set is selected"));
    }
    for (at, rule_set) in rule_sets.iter().enumerate() {
        if rule_sets[..at].iter().any(|other| other.id == rule_set.id) {
            return Err(NoVerdict::before_checking(format!(
                "the rule set {} is selected more than once",
                rule_set.short_name
            )));
        }
    }
    Ok(())
}

/// Checks the file up to the last look at whether it changed, which goes on in the background.
fn measure(
    check: &Check,
    progress: &dyn Progress,
    probe: fn() -> Option<u64>,
) -> Result<(Checked, PendingUnchanged), NoVerdict> {
    progress.step("opening input", 0);
    // Linux charges cached input pages to the control group. Read the allowance
    // before the hash fills that cache and reuse it on retries.
    // docs/adr/0421-read-the-memory-allowance-before-hashing-the-video.md
    let at_start = probe();
    let available = system_allowance(check, at_start);
    let check = &Check {
        most_memory: [check.memory, at_start].into_iter().flatten().min(),
        ..check.clone()
    };
    // Every byte is hashed before decoding begins (ADR 0503). Retries use the same hashes.
    let input = Input::read(&check.file, check.threads, at_start)?;
    let whole_file = check.time_range.is_none() && check.positions.is_none();
    let decode_threads = if whole_file && check.threads.get() >= 4 {
        (check.threads.get() / 4).clamp(2, 5)
    } else {
        1
    };
    let mut warned_memory = MemoryWarnings::default();
    check_using(
        check,
        &input,
        true,
        Decoding {
            threads: decode_threads,
            frames: None,
        },
        &mut warned_memory,
        available,
        progress,
    )
    .map_err(|no_verdict| {
        if no_verdict.refuses_the_file() {
            progress.step("checking that the file did not change", 96);
        }
        confirmed(no_verdict, &check.file, &input)
    })
}

/// `no_verdict`, or that the file changed when it refuses a file whose bytes are no longer the ones
/// the run started with: a file that is still being copied reads like a damaged one, and it must
/// not be sent back for that. Why:
/// `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.
fn confirmed(no_verdict: NoVerdict, path: &Path, input: &Input) -> NoVerdict {
    if !no_verdict.refuses_the_file() {
        return no_verdict;
    }
    match unchanged(path, input) {
        Ok(()) => no_verdict,
        Err(changed) => changed,
    }
}

// Decoding starts at the first frame, even for a late range. Stop after the trailing margin.
fn expected_frames(info: &VideoInfo, limited: Option<(TimeRange, Margins)>) -> Option<u64> {
    if info.animated_image {
        return None;
    }
    let Some((to, margins)) =
        limited.and_then(|(range, margins)| range.to().map(|to| (to, margins)))
    else {
        return info.frame_count;
    };
    let rate = info.frame_rate?;
    let end = to.checked_add(margins.after)?;
    let frames = (u128::from(end.numerator()) * u128::from(rate.numerator))
        / (u128::from(end.denominator().get()) * u128::from(rate.denominator));
    let count = u64::try_from(frames + 1).ok()?;
    Some(info.frame_count.map_or(count, |total| total.min(count)))
}

/// The position of the frame the flash maps are drawn over when no failure has a still: the one
/// in the middle of the video or of `range`, or its first as far as the file states no length.
fn map_frame_position(info: &VideoInfo, range: Option<TimeRange>) -> u64 {
    let at = |time: Seconds| {
        let rate = info.frame_rate?;
        let frames = u128::from(time.numerator()) * u128::from(rate.numerator)
            / (u128::from(time.denominator().get()) * u128::from(rate.denominator));
        u64::try_from(frames).ok()
    };
    let first = range.and_then(|range| at(range.from())).unwrap_or(0);
    // A range can end after the file does.
    let ends = [
        range.and_then(TimeRange::to).and_then(at),
        info.frame_count.filter(|_| !info.animated_image),
    ];
    let end = ends.into_iter().flatten().min().unwrap_or(first);
    first.midpoint(end.max(first))
}

fn replay_frames(stretches: &[(u64, u64)]) -> Option<u64> {
    stretches.iter().try_fold(0_u64, |sum, &(first, last)| {
        sum.checked_add(last.checked_sub(first)?)?.checked_add(1)
    })
}

/// Chooses how many FFmpeg decoder threads a parallel replay worker opens with:
/// `8` when running solo, `4` when sharing the machine with sibling replay workers,
/// always clamped to `max_replay_decode` (preserving single-threaded / `--threads 1` mode).
pub(super) fn replay_decode_threads(active_readers: usize, max_replay_decode: usize) -> usize {
    let target = match active_readers.max(1) {
        1 => 8,
        _ => 4,
    };
    target.min(max_replay_decode.max(1))
}

/// Returns whether a replay worker should drop and reopen its decoder to scale up
/// `decode_threads` before starting the next stretch.
#[expect(
    clippy::too_many_arguments,
    reason = "pure replay decoder reopen decision helper for unit testing"
)]
fn should_reopen_replay_decoder(
    cur_decode_threads: usize,
    desired_threads: usize,
    needs_seek: bool,
    can_seek: bool,
    has_first_ts: bool,
    first: u64,
    last: u64,
    seek_threshold: u64,
) -> bool {
    if desired_threads <= cur_decode_threads {
        return false;
    }
    needs_seek
        || (can_seek
            && has_first_ts
            && first >= seek_threshold
            && last.saturating_sub(first) >= seek_threshold)
}

/// Whether the decoder of a replay worker, which is at picture `position`, seeks to picture `first`. A seek
/// needs a picture before the one it is for, so the first picture of a file is only reached by opening the
/// file again. A seek that fails would end all seeks of the worker.
const fn seeks_in_replay(first: u64, position: u64, seek_threshold: u64) -> bool {
    first > 0 && (first < position || first - position >= seek_threshold)
}

/// The frames that hold every picture of a file whose picture size changes, up to the first picture
/// after the margin of the time range, which the analysis reads to learn that the range ended. Found
/// before the analysis starts again, so that a file whose size changes many times is analysed again
/// once. An error where a reading into these frames needs more memory than there is: the decoder holds
/// the first frame before the analysis asks.
fn frames_for_every_picture(
    check: &Check,
    options: &Options,
    start: Timestamp,
    limited: Option<(TimeRange, Margins)>,
    available_memory: Option<u64>,
) -> Result<Frames, NoVerdict> {
    let options = Options {
        picture_size: None,
        other_shapes: OtherShapes::Refused,
        ..options.clone()
    };
    let clock = Clock {
        first: start,
        grid: None,
        pass: None,
    };
    let end = limited.and_then(|(range, margins)| range.to()?.checked_add(margins.after));
    let video = VideoFile::open_with(&check.file, &options).map_err(|error| match error {
        DecodeError::TooManyPixels { size } => too_many_pixels(check, size, available_memory),
        error @ DecodeError::TooManyPixelsBeside { size } => {
            too_many_pixels_beside(check, &error, size, available_memory)
        }
        error => NoVerdict::decoding(&check.file, &PresentationDecodeError::Decode(error)),
    })?;
    let info = video.info().clone();
    let on_its_side = matches!(
        info.display_matrix,
        Some(DisplayMatrix::Orientation(orientation)) if orientation.transposed
    );
    let sizes = video.picture_sizes(|time| {
        end.is_some_and(|end| clock.seconds(time).is_ok_and(|time| time > end))
    });
    let frames = Frames::holding(
        &check.rule_sets,
        sizes,
        on_its_side,
        check.viewing_condition,
    )
    .map_err(|reason| match reason {
        NoFrames::Refused(reason) => NoVerdict::refused(&check.file, reason),
        NoFrames::Unfinished(reason) => NoVerdict::unfinished(&check.file, reason),
    })?;
    let (first, second) = shapes::readings(&check.rule_sets, Some(frames), &options);
    for reading in std::iter::once(first).chain(second) {
        let Some(size) = reading.options.picture_size else {
            continue;
        };
        let measured = check.of_the_same_frames(reading.rule_sets);
        let size = (size.width, size.height);
        let fit = memory_fit_of(&measured, size, &info, 1, available_memory);
        if let memory::Fit::Short(refusal) = fit {
            return Err(NoVerdict::unfinished(&check.file, refusal));
        }
    }
    Ok(frames)
}

/// How one run of the check decodes the file.
#[derive(Clone, Copy)]
struct Decoding {
    threads: usize,
    /// The frames that hold every picture, once one of another size asked for them.
    frames: Option<Frames>,
}

#[expect(
    clippy::too_many_lines,
    reason = "keeps decoding, range validation, analysis and report writing in execution order"
)]
fn check_using(
    check: &Check,
    input: &Input,
    parallel: bool,
    decoding: Decoding,
    warned_memory: &mut MemoryWarnings,
    available: Option<u64>,
    progress: &dyn Progress,
) -> Result<(Checked, PendingUnchanged), NoVerdict> {
    let path = &check.file;
    let Decoding {
        threads: decode_threads,
        frames,
    } = decoding;
    // The decoding that gives an error the last word: one thread, with the size found so far.
    let one_thread = Decoding {
        threads: 1,
        ..decoding
    };
    // They hold the pool of planes, so a restart drops them: the next check has a pool of its own.
    let (reading, other_reading) = shapes::readings(
        &check.rule_sets,
        frames,
        &Options {
            decode_threads,
            most_pixels: most_pixels(check, available),
            ..decoder_options()
        },
    );
    let options = reading.options;
    let mut video = match PresentedVideo::open_with(path, &options, Presentation::StoredPictures) {
        Ok(video) => video,
        Err(DecodeError::TooManyPixels { size }) => {
            return Err(too_many_pixels(check, size, available));
        }
        Err(error @ DecodeError::TooManyPixelsBeside { size }) => {
            return Err(too_many_pixels_beside(check, &error, size, available));
        }
        Err(_) if decode_threads > 1 => {
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                one_thread,
                warned_memory,
                available,
                progress,
            );
        }
        Err(error) => {
            let error = PresentationDecodeError::Decode(error);
            return Err(NoVerdict::decoding(path, &error));
        }
    };
    let info = video.info().clone();
    // Several decoder threads hold more pictures. They are for spare memory only: without this,
    // they could make the system end a run that one thread finishes. Why:
    // docs/adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md
    if decoder_threads(check, &info, parallel, decode_threads, available) < decode_threads {
        drop(video);
        drop((options, other_reading));
        return check_using(
            check,
            input,
            parallel,
            one_thread,
            warned_memory,
            available,
            progress,
        );
    }
    // A range given with a timecode or a frame number becomes a range in time once the file says
    // its frame rate and timecode.
    let resolved;
    let check = match check.positions {
        Some(positions) => {
            resolved = Check {
                time_range: Some(positions.resolve(&info).map_err(|reason| {
                    NoVerdict::unfinished(path, check.names.about_the_time_range(reason))
                })?),
                ..check.clone()
            };
            &resolved
        }
        None => check,
    };
    // The rule sets that measure these frames. The others measure theirs after them.
    let measured = &check.of_the_same_frames(reading.rule_sets);
    // Without this, a verdict could rest on a picture that a player crops before showing it.
    if let Some(refusal) = decoder::container_crop_refusal(&info) {
        return Err(NoVerdict::refused(path, refusal));
    }
    // Without this, a verdict could rest on a picture that a player turns, stretches or slants
    // in a way the analysis cannot follow. Why:
    // docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md.
    if let Some(refusal) = decoder::turn_refusal(&info) {
        return Err(NoVerdict::refused(path, refusal));
    }
    // Without this, a header that states a far pixel shape could make the analysis hold a
    // picture many times the stored one. Why:
    // docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md.
    if let Some(refusal) = decoder::pixel_shape_refusal(&info) {
        return Err(NoVerdict::refused(path, refusal));
    }
    // Without this, a picture too large for the machine ends the run with the system's kill or
    // an aborted allocation, and no message that says why.
    let mut frames_fit = memory_fit_with(measured, &info, 1, available);
    match &frames_fit {
        memory::Fit::Enough => {}
        memory::Fit::Perhaps(warning) => {
            warned_memory.give(info.shown_size(), path, warning, progress);
        }
        memory::Fit::Short(refusal) => {
            return Err(NoVerdict::unfinished(path, refusal.as_str()));
        }
    }
    let first = match video.next() {
        Some(Ok(frame)) => frame,
        Some(Err(PresentationDecodeError::Decode(DecodeError::TooManyPixels { size }))) => {
            return Err(too_many_pixels(check, size, available));
        }
        Some(Err(_)) | None if decode_threads > 1 => {
            drop(video);
            drop((options, other_reading));
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                one_thread,
                warned_memory,
                available,
                progress,
            );
        }
        None => return Err(NoVerdict::refused(path, "the file has no frames")),
        Some(Err(error)) => return Err(NoVerdict::decoding(path, &error)),
    };
    // The bounded pass doesn't read such frames and would only ask for the full analysis.
    let parallel = parallel && first.stripe_lines().is_none();
    let (mut analyzer, mut pictures, frames_ahead) = analyzer_for_with(
        measured,
        *first.format(),
        &info,
        parallel,
        decode_threads,
        available,
    )
    .map_err(|error| NoVerdict::analysis(path, &error))?;
    let gives_back_at_once =
        memory::GivesBackAtOnce::start(check.give_back_at_once, !analyzer.uses_bounds_pass());
    pictures.map_frame_at =
        (check.pictures && check.flash_maps).then(|| map_frame_position(&info, check.time_range));
    let limited = check.limited();
    let stage = if parallel {
        "analysing"
    } else {
        "full analysis"
    };
    progress.pass(stage, expected_frames(&info, limited), 65);
    let start = first.timestamp();
    let format = *first.format();
    let mut listener = Listener {
        path,
        progress,
        close_frames: (frames_fit == memory::Fit::Enough)
            .then(|| {
                let (width, height) = info.shown_size();
                let in_decoding = pictures_in_decoding(measured.threads.get(), decode_threads);
                let pictures = memory::decoder_pictures(&info.codec, width, height, in_decoding);
                CloseFrames::of(measured, &analyzer, &info, 1, pictures, available)
            })
            .flatten()
            .map(|close| CloseFrames {
                told: warned_memory.has(info.shown_size()),
                ..close
            }),
    };
    let read = decode(
        video,
        first,
        &mut analyzer,
        &mut listener,
        &mut pictures,
        frames_ahead,
    );
    // The fields don't warn of it again, and neither does another attempt at pictures of this size.
    if let Some(close) = listener.close_frames.filter(|close| close.found) {
        frames_fit = memory::Fit::Perhaps(close.warning);
        warned_memory.given_at = Some(info.shown_size());
    }
    let read = match read {
        Ok(read) => read,
        Err(_) if decode_threads > 1 => {
            drop(analyzer);
            drop(pictures);
            drop((options, other_reading));
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                one_thread,
                warned_memory,
                available,
                progress,
            );
        }
        Err(error) => return Err(error),
    };
    if let Some(PresentationDecodeError::Decode(DecodeError::TooManyPixels { size })) = read.refused
    {
        return Err(too_many_pixels(check, size, available));
    }
    // Shrinking a larger picture would lose detail of it, and one frame can't stand for two shapes. Why:
    // docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md and
    // docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md.
    if let Some(
        error @ PresentationDecodeError::Decode(
            DecodeError::LargerPicture { .. } | DecodeError::ShapeChanges { .. },
        ),
    ) = &read.refused
    {
        drop(analyzer);
        drop(pictures);
        progress.step("looking for the largest picture", 0);
        let frames = frames_for_every_picture(check, &options, start, limited, available)?;
        // The same frames would end at the same picture, again and again.
        if decoding.frames == Some(frames) {
            return Err(NoVerdict::decoding(path, error));
        }
        drop((options, other_reading));
        progress.step("restarting at the size of the largest picture", 0);
        return check_using(
            check,
            input,
            parallel,
            Decoding {
                frames: Some(frames),
                ..decoding
            },
            warned_memory,
            available,
            progress,
        );
    }
    let shared_pattern_scans = analyzer.shared_pattern_scans();
    if !analyzer.resolved() {
        drop(analyzer);
        drop(pictures);
        drop((options, other_reading));
        progress.step("restarting full analysis", 0);
        return check_using(
            check,
            input,
            false,
            decoding,
            warned_memory,
            available,
            progress,
        );
    }
    if let Some(error) = read.refused {
        if decode_threads > 1 {
            drop(analyzer);
            drop(pictures);
            drop((options, other_reading));
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                one_thread,
                warned_memory,
                available,
                progress,
            );
        }
        return Err(NoVerdict::decoding(path, &error));
    }
    if read.offers_one_frame {
        return Err(NoVerdict::still(path));
    }
    // The analysis met no picture that is too large. A limit could only take something from the report now,
    // because the readings after it can decode a little further than the analysis did.
    let options = Options {
        most_pixels: None,
        ..options
    };
    let other_reading = other_reading.map(|reading| shapes::Reading {
        options: Options {
            most_pixels: None,
            ..reading.options
        },
        ..reading
    });
    let (file_read, notes, kept_frame) = (read.decoded, read.notes, read.map_frame);
    let colours = read.colours;
    if let Some(reason) = check
        .positions
        .and_then(|_| time_range::Positions::rate_not_kept(&info, &notes))
    {
        let reason = check.names.about_the_time_range(reason);
        return Err(NoVerdict::unfinished(path, reason));
    }
    let end = file_read.end;
    if let (Some((range, _)), Some(end)) = (limited, end)
        && let Some(reason) =
            time_range::starts_after_the_file(range, end, file_read.clock.pass.is_some())
    {
        return Err(NoVerdict::unfinished(path, reason));
    }
    // The replay follows, and an analysis of the fields or for another display is in one pass.
    gives_back_at_once.first_pass_is_over();
    progress.step("checking recent frames", 65);
    if analyzer.release_pass1_flash_buffers() {
        options.plane_pool.clear();
        memory::reclaim_heap();
    }
    analyzer.replay_recent_arc(file_read.last_frame_ends, |position, frame| {
        pictures.capture_arc(position, frame);
    });
    let frames_read_from_memory = analyzer.frames_read_from_memory();
    analyzer.allow_retry();
    let one_display =
        displays::other_displays(format.colour.transfer, info.png_gamma_tag).is_empty();
    let is_interlaced = decoder::has_interlaced_frames(&info, &notes);
    let sizes_change =
        notes.enlarged_frames.is_some() || notes.pixels_made_square.is_some() || notes.crop_changes;
    // Whether every reading after the analysis opens the file as the analysis did.
    let one_reading = colours.is_none()
        && !sizes_change
        && !is_interlaced
        && one_display
        && other_reading.is_none();
    let mut marks_ahead = None;
    let workers_ended = Arc::<marks::Ended>::default();
    let replay_workers = replay_workers(&analyzer, check.threads.get()).and_then(NonZeroUsize::new);
    let replay_handled_parallel = if let Some(workers) = replay_workers {
        type StretchReq = (
            u64,
            u64,
            Option<seizurecheck_core::frame::Timestamp>,
            Vec<bool>,
            mpsc::SyncSender<(u64, Option<seizurecheck_core::frame::Frame>)>,
        );
        struct AsyncStretchReader {
            req_tx: Option<mpsc::Sender<StretchReq>>,
            handle: Option<thread::JoinHandle<()>>,
            live_readers: Arc<AtomicUsize>,
            ended: Arc<marks::Ended>,
        }
        impl Drop for AsyncStretchReader {
            fn drop(&mut self) {
                self.live_readers.fetch_sub(1, Ordering::AcqRel);
                self.req_tx = None;
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
                // A worker drops its reader after its threads and its analysis.
                self.ended.one_more();
            }
        }
        let base_worker_options = options.clone();
        let max_replay_decode = if options.decode_threads > 1 {
            check.threads.get().max(1)
        } else {
            1
        };
        let live_readers = Arc::new(AtomicUsize::new(0));
        let make_reader = || {
            live_readers.fetch_add(1, Ordering::AcqRel);
            let (req_tx, req_rx) = mpsc::channel::<StretchReq>();
            let r_path = path.clone();
            let mut r_opts = base_worker_options.clone();
            let readers_ref = Arc::clone(&live_readers);
            let handle = thread::spawn(move || {
                const SEEK_THRESHOLD: u64 = 250;
                let mut video: Option<PresentedVideo> = None;
                let mut cur_decode_threads = 0_usize;
                let mut position = 0_u64;
                let mut can_seek = true;
                for (first, last, first_ts, needed, frame_tx) in req_rx {
                    let desired_threads = replay_decode_threads(
                        readers_ref.load(Ordering::Acquire),
                        max_replay_decode,
                    );
                    let needs_seek_before = video.is_some()
                        && (first < position || first.saturating_sub(position) >= SEEK_THRESHOLD);
                    if video.is_some()
                        && should_reopen_replay_decoder(
                            cur_decode_threads,
                            desired_threads,
                            needs_seek_before,
                            can_seek,
                            first_ts.is_some(),
                            first,
                            last,
                            SEEK_THRESHOLD,
                        )
                    {
                        video = None;
                        position = 0;
                    }
                    if video.is_none() {
                        r_opts.decode_threads = desired_threads;
                        cur_decode_threads = desired_threads;
                        video = PresentedVideo::open_with(
                            &r_path,
                            &r_opts,
                            Presentation::StoredPictures,
                        )
                        .ok();
                        position = 0;
                    }
                    let Some(vid) = video.as_mut() else {
                        continue;
                    };
                    let mut sought_frame = None;
                    if can_seek
                        && seeks_in_replay(first, position, SEEK_THRESHOLD)
                        && let Some(target) = first_ts
                    {
                        if let Some(frame) = vid.seek_replay_to(target) {
                            position = first;
                            sought_frame = Some(frame);
                        } else {
                            can_seek = false;
                            video = PresentedVideo::open_with(
                                &r_path,
                                &r_opts,
                                Presentation::StoredPictures,
                            )
                            .ok();
                            position = 0;
                        }
                    } else if first < position {
                        video = PresentedVideo::open_with(
                            &r_path,
                            &r_opts,
                            Presentation::StoredPictures,
                        )
                        .ok();
                        position = 0;
                    }
                    let mut broken = false;
                    if let Some(vid) = video.as_mut() {
                        while position < first {
                            if !vid.skip_replay_picture() {
                                broken = true;
                                break;
                            }
                            position += 1;
                        }
                        if !broken {
                            let mut sent_ok = true;
                            if let Some(frame) = sought_frame {
                                let pos = position;
                                position += 1;
                                let keep = needed.first().copied().unwrap_or(true);
                                if frame_tx.send((pos, keep.then_some(frame))).is_err() {
                                    sent_ok = false;
                                }
                            }
                            if sent_ok {
                                while position <= last {
                                    let idx =
                                        usize::try_from(position - first).unwrap_or(usize::MAX);
                                    let keep = needed.get(idx).copied().unwrap_or(true);
                                    let item = if keep {
                                        let Some(Ok(frame)) = vid.next() else {
                                            broken = true;
                                            break;
                                        };
                                        Some(frame)
                                    } else {
                                        if !vid.skip_replay_picture() {
                                            broken = true;
                                            break;
                                        }
                                        None
                                    };
                                    let pos = position;
                                    position += 1;
                                    if frame_tx.send((pos, item)).is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if broken {
                        video = None;
                    }
                }
            });
            AsyncStretchReader {
                req_tx: Some(req_tx),
                handle: Some(handle),
                live_readers: Arc::clone(&live_readers),
                ended: Arc::clone(&workers_ended),
            }
        };
        let replay_started = std::sync::Once::new();
        let read_stretch =
            |reader: &mut AsyncStretchReader,
             first: u64,
             last: u64,
             first_ts: Option<Timestamp>,
             need_frame: &dyn Fn(u64) -> bool,
             emit: &mut dyn FnMut(u64, Option<Frame>) -> bool| {
                // Parallel workers choose retries as they go. No final count exists yet. When
                // `progress` panics, the next worker calls it again: `call_once` would panic there
                // with words of its own, which the caller could then get.
                replay_started.call_once_force(|_| {
                    progress.pass("parallel replay including retries", None, 80);
                });
                let Some(req_tx) = reader.req_tx.as_ref() else {
                    return;
                };
                let needed: Vec<bool> = (first..=last).map(need_frame).collect();
                let ahead = if reader.live_readers.load(Ordering::Acquire) <= 1 {
                    16
                } else {
                    REPLAY_FRAMES_AHEAD
                };
                let (frame_tx, frame_rx) = mpsc::sync_channel(ahead);
                if req_tx
                    .send((first, last, first_ts, needed, frame_tx))
                    .is_err()
                {
                    return;
                }
                for (pos, frame) in frame_rx {
                    progress.frame();
                    if !emit(pos, frame) {
                        break;
                    }
                }
            };
        if analyzer.release_pass1_buffers_if_ready() {
            options.plane_pool.clear();
            memory::reclaim_heap();
            // The replay drops its reader for areas of red before the first worker starts. That would be
            // taken for a worker that has ended, but then no failure is known.
            if check.pictures
                && one_reading
                && let Some(found) = analyzer.flash_failures_before_the_replay()
            {
                let source = marks::Source {
                    path,
                    options: &options,
                    first: file_read.clock.first,
                    threads: check.threads,
                    at_once: workers,
                    format,
                    viewing_condition: check.viewing_condition,
                };
                marks_ahead = marks::CountAhead::start(&source, &found, &workers_ended);
            }
        }
        if let Some(picture_capture) = pictures.capture_handle() {
            analyzer.replay_parallel_with_pictures(
                file_read.last_frame_ends,
                workers.get(),
                make_reader,
                read_stretch,
                |pos, frame| picture_capture.capture_arc(pos, frame),
            )
        } else {
            analyzer.replay_parallel(
                file_read.last_frame_ends,
                workers.get(),
                make_reader,
                read_stretch,
            )
        }
    } else {
        false
    };
    if replay_handled_parallel {
        workers_ended.all();
    } else {
        // This replay holds its memory until its end, so nothing is counted beside it.
        marks_ahead = None;
        // The replay measures patterns in detail with buffers of its own.
        if analyzer.release_pass1_buffers_if_ready() {
            options.plane_pool.clear();
            memory::reclaim_heap();
        }
        let stretches = analyzer.replay_stretches(file_read.last_frame_ends);
        if !stretches.is_empty() && {
            progress.pass("detailed replay", replay_frames(&stretches), 80);
            replay(
                path,
                &options,
                &stretches,
                progress,
                &mut analyzer,
                &mut pictures,
                frames_ahead,
            )
        } {
            loop {
                let retry = analyzer.retry_stretches();
                if retry.is_empty() {
                    break;
                }
                progress.pass("retrying replay", replay_frames(&retry), 85);
                if !replay(
                    path,
                    &options,
                    &retry,
                    progress,
                    &mut analyzer,
                    &mut pictures,
                    frames_ahead,
                ) {
                    break;
                }
            }
        }
    }
    progress.step("finishing analysis", 85);
    let Some(mut analysis) = file_read
        .finish(analyzer)
        .map_err(|error| NoVerdict::analysis(path, &error))?
    else {
        drop((pictures, marks_ahead));
        drop((options, other_reading));
        progress.step("restarting full analysis", 0);
        return check_using(
            check,
            input,
            false,
            decoding,
            warned_memory,
            available,
            progress,
        );
    };
    options.plane_pool.clear();
    memory::reclaim_heap();
    // Every later reading of a video whose colours, picture sizes or crop change says so, and so never seeks past
    // the headers of a part. The replay above may do so: it compares each frame with the one analysed before.
    let options = Options {
        colours: colours.as_ref().map(|_| analysis.format.colour),
        sizes_change,
        ..options.clone()
    };
    if let Some(parts) = &colours {
        parts.keep_own(&mut analysis);
    }
    let decided = every_interpretation(&info, &notes, &options, file_read.clock, colours.as_ref());
    let range_end = check.time_range.and_then(TimeRange::to);
    let stated_entries = mapping::entries(&analysis, file_read.clock, &decided, range_end)
        .map_err(NoVerdict::run)?;
    // Why a file that states a display gamma is measured on a television too:
    // docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md, and
    // why a PNG that states a gamma is measured on the sRGB curve too:
    // docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md.
    let stated_transfer = analysis.format.colour.transfer;
    let found = colours::Found::in_reading(&analysis, colours.as_ref());
    let two_kinds_of_frame = other_reading.is_some();
    let main_entries = on_every_display(
        measured,
        &options,
        &info,
        progress,
        available,
        &found,
        stated_entries,
    )?;
    let mut frame_entries = main_entries.clone();
    let mut again = Vec::new();
    let further = further_readings(measured, &options, other_reading, &info, colours.as_ref());
    for (reading, stage) in further.iter().cloned() {
        let other = measure_reading(check, reading, &info, progress, available, stage)?;
        check_the_same_frames(path, &found, &other)?;
        let before = shapes::listed_before(&frame_entries, &other.entries);
        frame_entries = shapes::joined(&check.rule_sets, frame_entries, &other.entries)
            .map_err(NoVerdict::run)?;
        again.push((other, before));
    }
    let waiting = pictures.waiting().clone();
    let mut pictures = Some(pictures);
    let mut preloaded_stills = None;
    let mut wants_stills = false;
    // What the report says of the pixels over the limit, counted before the file is checked for
    // changes.
    let marks_source = marks::Source {
        path,
        options: &options,
        first: file_read.clock.first,
        threads: check.threads,
        // The still frames leave room only for a count that runs beside the report. The others count
        // one stretch after the other.
        at_once: replay_workers
            .filter(|_| replay_handled_parallel && !is_interlaced && again.is_empty())
            .unwrap_or(NonZeroUsize::MIN),
        format: analysis.format,
        viewing_condition: analysis.viewing_condition,
    };
    let mut marks = Vec::new();
    let mut frames_counted_beside_the_report = Arc::default();
    let mut early_unchanged: Option<PendingUnchanged> = None;

    // Why an interlaced file is measured twice:
    // docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md.
    let fields = if is_interlaced {
        let first = shapes::Reading {
            rule_sets: measured.rule_sets.clone(),
            options: options.clone(),
        };
        measure_fields(
            check,
            std::iter::once(&first).chain(further.iter().map(|(reading, _)| reading)),
            &info,
            progress,
            &frames_fit,
            available,
        )?
    } else {
        FieldMeasurement::NotInterlaced
    };
    // On progressive inputs, once every read of `path` is confirmed complete, start the final
    // SHA3-256 unchanged-file verification immediately so it overlaps still collection (when 0
    // stills are missing), Report::new, JSON serialization, and HTML streaming.
    if !is_interlaced {
        if check.pictures {
            let none_before = vec![0; main_entries.len()];
            let wanted = wanted_stills(&main_entries, &none_before, file_read.clock)
                .map_err(NoVerdict::run)?;
            wants_stills = !wanted.is_empty();
            let mut pics = pictures.take().expect("pictures available once");
            let plan = marks::plan(&analysis, &main_entries, &none_before, one_display);
            let has_every_still = pics.finish_and_check_all(&wanted);
            // Later readings count in the same file, and the last look at it waits for one count. Still
            // frames in memory get all that is left of it, as with few threads.
            let beside_the_report = plan.reads_the_file()
                && again.is_empty()
                && check.threads.get() >= WRITE_BESIDE_THE_MARKS
                && waiting.wait_in_a_file();
            // A count begun before has no failure left to mark then, or would hold memory that the still
            // frames need. It ends before their room is measured.
            if !beside_the_report && marks_ahead.take().is_some() {
                options.plane_pool.clear();
            }
            let no_more_reads = has_every_still && !plan.reads_the_file() && again.is_empty();
            if no_more_reads {
                early_unchanged = Some(PendingUnchanged::start(path, input));
            }
            progress.step("reading still frames", 93);
            // The analysis is over, so the pictures may take what memory is left.
            let mut left = memory::left(check.most_memory);
            if beside_the_report {
                // For a disk that gets full while the missing ones are read.
                left = left.map(|left| left.saturating_sub(marks_source.bytes_to_count()));
            }
            waiting.may_take(left_beside_the_decoders(check, &info, decode_threads, left));
            let mut stills = stills::read_encoded_with_cache(
                path,
                &options,
                progress,
                None,
                &wanted,
                pics,
                check.threads,
            )?;
            if beside_the_report {
                let (later, count) = plan.beside_the_report(marks_ahead.take());
                marks = later;
                frames_counted_beside_the_report = count.frames();
                let count = count.into_work(&marks_source);
                early_unchanged = Some(PendingUnchanged::start_after(path, input, count));
            } else {
                marks = plan.carry_out(&marks_source, progress);
            }
            let (read_again, any_wanted) =
                stills_read_again(&again, &marks_source, &waiting, progress)?;
            wants_stills |= any_wanted;
            stills.extend(read_again);
            marks.extend(marks_read_again(
                &again,
                &marks_source,
                one_display,
                progress,
            ));
            preloaded_stills = Some(stills);
            if !no_more_reads && !beside_the_report {
                early_unchanged = Some(PendingUnchanged::start(path, input));
            }
        } else {
            drop(pictures.take());
            early_unchanged = Some(PendingUnchanged::start(path, input));
        }
    }
    // The analysis of a short time range of a long file is over before its fingerprint is.
    progress.step("taking the fingerprint of the file", 93);
    let input_file = input.reported(path)?;
    progress.step("building report", 93);
    let entries = displays::with_the_lenient_reading(match &fields {
        FieldMeasurement::Measured(fields) => both_ways(&frame_entries, &fields.entries)?,
        _ => frame_entries.clone(),
    });
    let viewing_condition =
        mapping::viewing_condition(analysis.viewing_condition, &analysis.format)
            .map_err(NoVerdict::run)?;
    let stream = mapping::Stream {
        codec: &info.codec,
        container: &info.container,
        index: info.stream,
        frames: analysis.frames,
        start_timecode: info.start_timecode.as_ref(),
    };
    let video = mapping::video(&analysis.format, end, &notes, file_read.clock, stream)
        .map_err(NoVerdict::run)?;
    let empty_frame_slots = video.empty_frame_slots;
    let unstated_length = video.unstated_length;
    let not_covered = not_covered(&info, &notes, &fields, &video, limited.is_some());
    let inconsistent = |error| NoVerdict::run(format!("the report is inconsistent: {error}"));
    let results = entries.iter().map(|entry| entry.result.clone()).collect();
    let tool_version = env!("CARGO_PKG_VERSION");
    let mut report = match &fields {
        FieldMeasurement::Measured(fields) => Report::measured_both_ways(
            tool_version,
            input_file,
            video,
            viewing_condition,
            not_covered,
            results,
            crate::presentation::report(
                fields.state,
                fields.stopped.clone(),
                &fields.entries,
                &frame_entries,
                fields.decoded.clock,
                &fields.notes,
                stated_transfer,
                stream,
            )
            .map_err(NoVerdict::run)?,
        ),
        _ => Report::new(
            tool_version,
            input_file,
            video,
            viewing_condition,
            not_covered,
            results,
        ),
    }
    .map_err(inconsistent)?;
    let from_counts_frames = check
        .positions
        .is_some_and(time_range::Positions::starts_at_a_frame);
    let stated =
        limited.map(|(range, margins)| file_read.stated(range, margins, from_counts_frames));
    if let Some(stated) = stated {
        report = report.of_time_range(stated).map_err(inconsistent)?;
    }

    let mut stills = preloaded_stills.unwrap_or_default();
    if is_interlaced && let Some(pictures) = pictures.take().filter(|_| check.pictures) {
        let left = memory::left(check.most_memory);
        waiting.may_take(left_beside_the_decoders(check, &info, decode_threads, left));
        progress.step("reading still frames", 93);
        let none_before = vec![0; main_entries.len()];
        let wanted =
            wanted_stills(&main_entries, &none_before, file_read.clock).map_err(NoVerdict::run)?;
        wants_stills = !wanted.is_empty();
        stills = stills::read_encoded_with_cache(
            path,
            &options,
            progress,
            None,
            &wanted,
            pictures,
            check.threads,
        )?;
        let (read_again, any_wanted) =
            stills_read_again(&again, &marks_source, &waiting, progress)?;
        wants_stills |= any_wanted;
        stills.extend(read_again);
        if let FieldMeasurement::Measured(fields) = &fields {
            progress.step("reading field stills", 94);
            for reading in &fields.readings {
                // The failures of the frames come first.
                let before: Vec<usize> = shapes::listed_before(&frame_entries, &reading.entries)
                    .into_iter()
                    .zip(&reading.before)
                    .map(|(of_the_frames, of_the_fields)| of_the_frames + of_the_fields)
                    .collect();
                let wanted = wanted_stills(&reading.entries, &before, fields.decoded.clock)
                    .map_err(NoVerdict::run)?;
                wants_stills |= !wanted.is_empty();
                stills.extend(stills::read_encoded(
                    path,
                    &reading.options,
                    progress,
                    Some(fields.state),
                    &wanted,
                    waiting.clone(),
                    check.threads,
                )?);
            }
        }
        marks = marks::plan(&analysis, &main_entries, &none_before, one_display)
            .carry_out(&marks_source, progress);
        marks.extend(marks_read_again(
            &again,
            &marks_source,
            one_display,
            progress,
        ));
        if let FieldMeasurement::Measured(fields) = &fields {
            marks.extend(marks::of_fields(&fields.entries, &frame_entries));
        }
    }
    // The still of the first failure listed shows where the video fails. A video without a failure
    // has the frame kept from the analysis.
    // Pictures that were given up leave the maps without one.
    let map_frame = match (stills.first(), kept_frame) {
        // A map lies in the frames its rule set measured, and one picture can't show both kinds.
        _ if two_kinds_of_frame => None,
        (Some(still), _) => still
            .data
            .to_validated_uri()
            .ok()
            .map(|data_uri| report::MapFrame {
                time: still.time,
                data_uri,
            }),
        (None, Some(kept)) => Some(report::MapFrame {
            time: file_read
                .clock
                .time(kept.timestamp)
                .map_err(NoVerdict::run)?,
            data_uri: kept.data_uri,
        }),
        (None, None) => None,
    };
    // Only a count beside the report still reads the input file, and the last look then waits for it.
    let unchanged = early_unchanged.unwrap_or_else(|| PendingUnchanged::start(path, input));
    let notices = notices(&info, empty_frame_slots, unstated_length)
        .into_iter()
        .chain(displays::notice(
            stated_transfer,
            info.png_gamma_tag,
            &check.rule_sets,
        ))
        .chain(fields.notices())
        .collect();
    let checked = Checked {
        report,
        notices,
        stills,
        marks,
        map_frame,
        waiting,
        wants_stills,
        most_memory: check.most_memory,
        shared_pattern_scans,
        frames_read_from_memory,
        frames_counted_beside_the_report,
        threads: check.threads,
    };
    Ok((checked, unchanged))
}

/// Everything in this file that a pass says nothing about, but for what lies outside a time range,
/// which [`Report::of_time_range`] adds.
fn not_covered(
    info: &VideoInfo,
    notes: &Notes,
    fields: &FieldMeasurement,
    video: &report::Video,
    of_a_time_range: bool,
) -> Vec<report::NotCovered> {
    let measured = match fields {
        FieldMeasurement::Measured(fields) => Some(fields),
        FieldMeasurement::NotInterlaced | FieldMeasurement::NotMeasured(_) => None,
    };
    let between_fields = measured.map_or_else(
        || decoder::has_interlaced_frames(info, notes),
        |fields| fields.stopped.is_some(),
    );
    let mut not_checked = not_checked(between_fields);
    not_checked.extend(measured.and_then(|fields| {
        unchecked_field_order(fields.container_order, fields.state.field_order)
    }));
    not_checked
        .into_iter()
        .map(|kind| match (kind, fields.incomplete()) {
            (NotChecked::FlashesBetweenFields, Some(reason)) => {
                mapping::not_checked(kind).because(reason)
            }
            _ => mapping::not_checked(kind),
        })
        .chain(video.not_covered(of_a_time_range))
        .chain(decoder::not_analysed(info, notes))
        .collect()
}

#[cfg(test)]
fn analyzer_for(
    check: &Check,
    format: seizurecheck_core::frame::FrameFormat,
    info: &VideoInfo,
    parallel: bool,
) -> Result<(ParallelAnalyzer, stills::Pictures), AnalysisError> {
    let available = system_allowance(check, memory::available());
    analyzer_for_with(check, format, info, parallel, 1, available)
        .map(|(analyzer, pictures, _)| (analyzer, pictures))
}

fn analyzer_for_with(
    check: &Check,
    format: seizurecheck_core::frame::FrameFormat,
    info: &VideoInfo,
    parallel: bool,
    decode_threads: usize,
    available_memory: Option<u64>,
) -> Result<(ParallelAnalyzer, stills::Pictures, usize), AnalysisError> {
    let bytes = check.memory.or(available_memory).unwrap_or(0);
    let pixels = u64::from(format.width) * u64::from(format.height);
    let size = (format.width, format.height);
    let pass = if parallel {
        pass_within(check, &format, size, info, decode_threads, bytes)
    } else {
        Pass::Single
    };
    let schedule = if pass == Pass::SmallParallel {
        small_parallel_schedule(pixels)
    } else {
        plan_parallel_schedule(
            pass == Pass::Parallel,
            check.pictures,
            has_patterns(check),
            check.rule_sets.len(),
            check.threads.get(),
            pixels,
            bytes,
            parallel_reserve(check, size, info, decode_threads),
        )
    };
    let small = pass == Pass::SmallParallel;
    let set_pattern_workers = small
        || (pass == Pass::Parallel
            && has_patterns(check)
            && schedule.granted_pattern_workers > schedule.default_pattern_workers);
    ParallelAnalyzer::with_options(
        &check.rule_sets,
        check.viewing_condition,
        format,
        ParallelOptions {
            time_range: check.time_range,
            margins: check.margins,
            threads: check.threads,
            pattern_bounds: pass != Pass::Single,
            image_bytes: schedule.image_bytes,
            queue_capacity: schedule.queue_capacity,
            pattern_workers: set_pattern_workers.then_some(schedule.granted_pattern_workers),
            pattern_queue: small.then_some(SMALL_PASS_PATTERN_QUEUE),
            batch_frames: small.then_some(SMALL_PASS_FRAMES),
            recent_bytes: schedule.recent_budget.unwrap_or(0),
            flash_maps: check.flash_maps,
        },
    )
    .map(|analyzer| {
        (
            analyzer,
            stills::Pictures::new(
                schedule.image_bytes,
                WaitingPictures::beside(check.picture_cache_dir.clone()),
            ),
            schedule.frames_ahead,
        )
    })
}

/// How the frames of a file are analysed, from the least memory to the most. The results are the
/// same. Why:
/// `docs/adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Pass {
    /// Every frame is measured in detail at once.
    Single,
    /// The parallel pass with short queues and small batches.
    SmallParallel,
    /// The parallel pass with the queues and batches that go fastest.
    Parallel,
}

/// The pass over pictures of `format` and `size` that `bytes` of memory are enough for, beside the
/// pictures that `decode_threads` decoder threads hold.
fn pass_within(
    check: &Check,
    format: &seizurecheck_core::frame::FrameFormat,
    size: (u32, u32),
    info: &VideoInfo,
    decode_threads: usize,
    bytes: u64,
) -> Pass {
    if !has_a_parallel_pass(check, format) {
        Pass::Single
    } else if bytes >= parallel_reserve(check, size, info, decode_threads) {
        Pass::Parallel
    } else if has_patterns(check)
        && check.threads.get() >= 4
        && bytes >= small_parallel_reserve(check, size, info, decode_threads)
    {
        Pass::SmallParallel
    } else {
        Pass::Single
    }
}

/// Whether a rule set of `check` measures patterns. The others gain nothing from pattern bounds.
fn has_patterns(check: &Check) -> bool {
    check.rule_sets.iter().any(|rule| rule.pattern.is_some())
}

/// Whether the parallel pass can measure pictures of `format` in this check, given the memory.
fn has_a_parallel_pass(check: &Check, format: &seizurecheck_core::frame::FrameFormat) -> bool {
    check.time_range.is_none()
        && format.field_order == seizurecheck_core::frame::FieldOrder::Progressive
        && matches!(
            format.colour.transfer,
            seizurecheck_core::colour::Transfer::SdrVideo
                | seizurecheck_core::colour::Transfer::Srgb
        )
}

/// The memory from which the parallel pass runs on pictures of `width` by `height` pixels, with
/// those that `decode_threads` decoder threads hold.
fn parallel_reserve(
    check: &Check,
    (width, height): (u32, u32),
    info: &VideoInfo,
    decode_threads: usize,
) -> u64 {
    let pixels = u64::from(width) * u64::from(height);
    let queues = parallel_buffer_bytes(pixels, check.rule_sets.len(), check.threads.get());
    let rate = frames_per_second(info, 1);
    memory::needed_at_most(&planned(check, (width, height), rate))
        .saturating_mul(2)
        .saturating_add(queues)
        .saturating_add(held_in_decoding(
            check,
            (width, height),
            info,
            decode_threads,
        ))
}

/// The same for the small parallel pass: the estimate for video that flashes over the whole frame and
/// has two close frames, and what this pass was measured to hold above one pass. With less it could run
/// out of memory at such a pair where one pass still fits.
fn small_parallel_reserve(
    check: &Check,
    (width, height): (u32, u32),
    info: &VideoInfo,
    decode_threads: usize,
) -> u64 {
    let pixels = u64::from(width) * u64::from(height);
    let rate = frames_per_second(info, 1);
    memory::needed_with_close_frames(&planned(check, (width, height), rate))
        .saturating_add(pixels.saturating_mul(SMALL_PASS_PER_PIXEL))
        .saturating_add(held_in_decoding(
            check,
            (width, height),
            info,
            decode_threads,
        ))
}

/// The memory for the pictures that `decode_threads` decoder threads hold in `check`.
fn held_in_decoding(
    check: &Check,
    (width, height): (u32, u32),
    info: &VideoInfo,
    decode_threads: usize,
) -> u64 {
    let pictures = pictures_in_decoding(check.threads.get(), decode_threads);
    memory::decoder_pictures(&info.codec, width, height, pictures)
}

/// Number of concurrent post-Pass-1 replay workers, or `None` when sequential replay is used.
/// 2 below 18 threads and 3 from there on. Each worker has at least 4 threads. A third one saves
/// time in the replay, and a fourth costs more memory than its time is worth. After the small
/// parallel pass there are always 2, to keep the replay near the memory that pass runs in.
/// Why:
/// `docs/adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md`.
fn replay_worker_count(threads: usize, small_pass: bool) -> Option<usize> {
    let most = if small_pass { 2 } else { 3 };
    (threads >= 8).then(|| (threads / 6).clamp(2, most))
}

/// The replay workers after the pass that `analyzer` ran. Only the small parallel pass sets the
/// frames of a batch.
fn replay_workers(analyzer: &ParallelAnalyzer, threads: usize) -> Option<usize> {
    replay_worker_count(threads, analyzer.batch_frames().is_some())
}

/// The most pictures that decoders with several threads hold at once in a check on `threads`
/// threads whose main pass decodes on `decode_threads`, one picture for each decoder thread: in
/// the main pass, in the readers of the parallel replay, or in the readers of the missing stills.
/// These come one after the other. The replay is counted as after the full pass: after the small
/// one it can have one reader fewer. The count of the marked pixels has another decoder beside the
/// replay for each worker that has ended, with as many threads as one of several readers.
fn pictures_in_decoding(threads: usize, decode_threads: usize) -> usize {
    if decode_threads <= 1 {
        return 0;
    }
    // The readers open their decoders with 4 threads while there are several of them. The last one
    // left can open its decoder again with 8, while the others still close theirs.
    let replay = replay_worker_count(threads, false).map_or(0, |readers| {
        replay_decode_threads(1, threads) + (readers - 1) * replay_decode_threads(readers, threads)
    });
    replay.max(pictures_in_decoding_for_stills(threads, decode_threads))
}

/// The same once the analysis is over: the readers of the missing stills, or one decoder with the
/// threads of the main pass.
fn pictures_in_decoding_for_stills(threads: usize, decode_threads: usize) -> usize {
    if decode_threads <= 1 {
        return 0;
    }
    decode_threads.max(stills::seeking_workers(threads) * stills::SEEKING_DECODER_THREADS)
}

/// The memory the pictures that wait for the report may take once the analysis is over: the `left`
/// memory without what `decode_threads` decoder threads hold while they read the missing stills.
/// Only `ProRes` pictures are taken off, and only with several threads. The rest stays uncounted, as in
/// `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`. Why:
/// `docs/adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md`.
fn left_beside_the_decoders(
    check: &Check,
    info: &VideoInfo,
    decode_threads: usize,
    left: Option<u64>,
) -> Option<u64> {
    let (width, height) = info.shown_size();
    let pictures = pictures_in_decoding_for_stills(check.threads.get(), decode_threads);
    let held = memory::decoder_pictures(&info.codec, width, height, pictures);
    left.map(|left| left.saturating_sub(held))
}

/// The threads that decode the main pass: the `offered` ones, or one when the memory is too small for
/// the pictures that several hold beside the estimate for video that flashes over the whole frame,
/// with the fields of interlaced video counted. Also one when the pictures would take the memory
/// that a `parallel` pass needs to run, or to run with its longer queue.
fn decoder_threads(
    check: &Check,
    info: &VideoInfo,
    parallel: bool,
    offered: usize,
    available_memory: Option<u64>,
) -> usize {
    let (width, height) = info.shown_size();
    let pictures = held_in_decoding(check, (width, height), info, offered);
    let Some(allowed) = check.memory.or(available_memory).filter(|_| pictures > 0) else {
        return offered;
    };
    let interlaced = info.format.field_order != FieldOrder::Progressive;
    let rate = frames_per_second(info, if interlaced { 2 } else { 1 });
    let analysis = memory::needed_at_most(&planned(check, (width, height), rate));
    let pass = |threads| pass_within(check, &info.format, (width, height), info, threads, allowed);
    let cost_a_parallel_pass = parallel && pass(offered) < pass(1);
    if analysis.saturating_add(pictures) > allowed || cost_a_parallel_pass {
        1
    } else {
        offered
    }
}

/// The stated frame rate times `factor`, rounded up to whole frames per second.
fn frames_per_second(info: &VideoInfo, factor: u64) -> Option<u64> {
    info.frame_rate
        .map(|rate| (u64::from(rate.numerator) * factor).div_ceil(u64::from(rate.denominator)))
}

#[derive(Debug, PartialEq, Eq)]
struct ParallelSchedule {
    frames_ahead: usize,
    queue_capacity: usize,
    default_pattern_workers: usize,
    granted_pattern_workers: usize,
    recent_budget: Option<usize>,
    image_bytes: u64,
}

/// The schedule of the small parallel pass on frames of `pixels` pixels.
fn small_parallel_schedule(pixels: u64) -> ParallelSchedule {
    ParallelSchedule {
        frames_ahead: SMALL_PASS_FRAMES.min(default_frames_ahead(pixels)),
        queue_capacity: SMALL_PASS_FRAMES,
        default_pattern_workers: SMALL_PASS_PATTERN_WORKERS,
        granted_pattern_workers: SMALL_PASS_PATTERN_WORKERS,
        recent_budget: None,
        image_bytes: 0,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "pure scheduler calculation over CLI memory, thread, and rule-set parameters"
)]
fn plan_parallel_schedule(
    parallel: bool,
    capture: bool,
    has_patterns: bool,
    rule_sets_len: usize,
    threads: usize,
    pixels: u64,
    bytes: u64,
    reserve: u64,
) -> ParallelSchedule {
    let mut spare = if parallel {
        bytes.saturating_sub(reserve)
    } else {
        0
    };
    // The longer queue counts before it is granted, so that frames of a high bit depth or a run
    // with little memory stay within the memory estimate.
    let extra_queue_frames = u64::try_from(PARALLEL_QUEUE_LARGE - PARALLEL_QUEUE_DEFAULT)
        .expect("queue frame delta fits u64");
    let extra_queue_bytes = pixels.saturating_mul(6).saturating_mul(extra_queue_frames);
    let queue_capacity = if parallel && threads >= 4 && spare >= extra_queue_bytes {
        spare = spare.saturating_sub(extra_queue_bytes);
        PARALLEL_QUEUE_LARGE
    } else {
        PARALLEL_QUEUE_DEFAULT
    };
    let target_pattern_workers = if threads >= 16 {
        (threads / 3).clamp(4, 8)
    } else if threads >= 8 {
        (threads / 2).min(6)
    } else if threads >= 4 {
        2
    } else {
        1
    };
    let default_pattern_workers = target_pattern_workers.min(rule_sets_len.saturating_mul(2));
    let mut granted_pattern_workers = default_pattern_workers;
    if parallel && has_patterns && target_pattern_workers > default_pattern_workers {
        let per_worker = pixels.saturating_mul(48);
        if let Some(affordable_u64) = spare.checked_div(per_worker) {
            let wanted = target_pattern_workers - default_pattern_workers;
            let affordable = usize::try_from(affordable_u64).unwrap_or(usize::MAX);
            let extra = wanted.min(affordable);
            granted_pattern_workers += extra;
            spare = spare.saturating_sub(per_worker.saturating_mul(extra as u64));
        }
    }
    let recent_cap = if pixels > 500_000 {
        pixels.saturating_mul(96)
    } else {
        pixels.saturating_mul(6 * 256)
    };
    let recent_budget = if parallel && has_patterns && rule_sets_len >= 6 && threads >= 12 {
        usize::try_from(recent_cap).ok()
    } else if parallel && has_patterns && threads >= 8 && spare > 0 {
        let half_spare = (spare / 2).min(recent_cap);
        spare = spare.saturating_sub(half_spare);
        usize::try_from(half_spare).ok()
    } else {
        None
    };
    let image_bytes = if capture && parallel {
        spare.min(4 * 1024 * 1024 * 1024)
    } else {
        0
    };
    ParallelSchedule {
        frames_ahead: default_frames_ahead(pixels),
        queue_capacity,
        default_pattern_workers,
        granted_pattern_workers,
        recent_budget,
        image_bytes,
    }
}

/// How many frames of `pixels` pixels the decoder may be ahead of the analysis: up to
/// [`FRAMES_AHEAD_DEFAULT`], as many as fit in [`BYTES_AHEAD_DEFAULT`], and at least one, so that
/// decoding and analysis still run side by side.
fn default_frames_ahead(pixels: u64) -> usize {
    let frame = pixels.saturating_mul(MOST_BYTES_PER_DECODED_PIXEL).max(1);
    usize::try_from(BYTES_AHEAD_DEFAULT / frame)
        .unwrap_or(usize::MAX)
        .clamp(1, FRAMES_AHEAD_DEFAULT)
}

/// Recent luminance for two pattern detectors per rule, plus 16 queued pictures and
/// 32 recent pictures per worker. A decoded picture holds up to six bytes per pixel.
fn parallel_buffer_bytes(pixels: u64, rules: usize, threads: usize) -> u64 {
    let rules = u64::try_from(rules).expect("the selected rules fit in 64 bits");
    let threads = u64::try_from(threads).expect("the thread count fits in 64 bits");
    let possible_workers = rules.saturating_mul(2);
    let workers = possible_workers.min(threads);
    let history = rules.saturating_mul(2 * 32 * 4);
    let pictures = workers.saturating_mul((16 + 32) * 6);
    pixels.saturating_mul(history.saturating_add(pictures))
}

#[cfg(test)]
fn memory_fit(check: &Check, info: &VideoInfo, rate_factor: u64) -> memory::Fit {
    let available = system_allowance(check, memory::available());
    memory_fit_with(check, info, rate_factor, available)
}

/// Whether an analysis of pictures of the file at `rate_factor` times its frame rate fits in the
/// memory it may take. Without this, a picture too large for the machine ends the run with the
/// system's kill or an aborted allocation, and no message that says why.
fn memory_fit_with(
    check: &Check,
    info: &VideoInfo,
    rate_factor: u64,
    available_memory: Option<u64>,
) -> memory::Fit {
    // The frames the analysis holds are those as shown, stretched to square pixels.
    memory_fit_of(
        check,
        info.shown_size(),
        info,
        rate_factor,
        available_memory,
    )
}

/// The same for frames of `size` square pixels, whatever `info` says of the size.
fn memory_fit_of(
    check: &Check,
    size: (u32, u32),
    info: &VideoInfo,
    rate_factor: u64,
    available_memory: Option<u64>,
) -> memory::Fit {
    let Some(allowed) = allowed_memory(check, available_memory) else {
        return memory::Fit::Enough;
    };
    let rate = frames_per_second(info, rate_factor);
    memory::fit(&planned(check, size, rate), allowed, check.names)
}

/// The most pixels a coded picture of the file may have, so that the decoder takes no memory for one
/// whose analysis can't fit. `None` when the system does not say how much memory there is. Why:
/// `docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`.
fn most_pixels(check: &Check, available_memory: Option<u64>) -> Option<u64> {
    let allowed = allowed_memory(check, available_memory)?;
    of_each_part(check, |part| memory::most_pixels(part, allowed))
        .into_iter()
        .max()
}

/// What `of` says of the rule sets that measure the same frames where the shape of the pictures changes. They
/// are analysed one after the other then, so each part needs less memory.
fn of_each_part(check: &Check, of: impl Fn(&memory::Planned<'_>) -> u64) -> Vec<u64> {
    shapes::read_on_their_own(&check.rule_sets)
        .into_iter()
        .filter(|rule_sets| !rule_sets.is_empty())
        .map(|rule_sets| of(&planned(&check.of_the_same_frames(rule_sets), (1, 1), None)))
        .collect()
}

/// Why the decoder took no picture of `size`, which has more than [`most_pixels`].
fn too_many_pixels(check: &Check, size: PictureSize, available_memory: Option<u64>) -> NoVerdict {
    let fit = allowed_memory(check, available_memory).map(|allowed| {
        let planned = planned(check, (size.width, size.height), None);
        memory::fit(&planned, allowed, check.names)
    });
    if let Some(memory::Fit::Short(refusal)) = fit {
        return NoVerdict::unfinished(&check.file, refusal);
    }
    NoVerdict::unfinished(&check.file, DecodeError::TooManyPixels { size })
}

/// The same for a picture of `size` beside the video, which `error` tells of.
fn too_many_pixels_beside(
    check: &Check,
    error: &DecodeError,
    size: PictureSize,
    available_memory: Option<u64>,
) -> NoVerdict {
    let pixels = u64::from(size.width) * u64::from(size.height);
    let needed = of_each_part(check, |part| memory::needed_beside(part, pixels))
        .into_iter()
        .min();
    let reason = allowed_memory(check, available_memory)
        .zip(needed)
        .map_or_else(
            || error.to_string(),
            |(allowed, needed)| format!("{error}, and {}", allowed.too_little(needed, check.names)),
        );
    NoVerdict::unfinished(&check.file, reason)
}

/// The memory the analysis may take, or `None` when the system does not say.
fn allowed_memory(check: &Check, available_memory: Option<u64>) -> Option<memory::Allowed> {
    check
        .memory
        .map(memory::Allowed::Stated)
        .or_else(|| available_memory.map(memory::Allowed::Available))
}

/// The analysis of `check` whose memory is estimated.
fn planned(
    check: &Check,
    (width, height): (u32, u32),
    frames_per_second: Option<u64>,
) -> memory::Planned<'_> {
    memory::Planned {
        width,
        height,
        frames_per_second,
        rule_sets: &check.rule_sets,
        maps: check.flash_maps,
        viewing_condition: check.viewing_condition,
    }
}

/// Warns that an analysis may not fit in memory: the analysis starts, and the caller learns before
/// it starts that the system may end it.
fn warn_of_memory(path: &Path, warning: &str, progress: &dyn Progress) {
    progress.warn(&format!("{}: {warning}.", path.display()));
}

/// The memory warnings of the attempts at one file. An attempt gives another warning only for pictures
/// of another size, because only that changes what the analysis needs.
#[derive(Default)]
struct MemoryWarnings {
    /// The size of the pictures that the last warning is about.
    given_at: Option<(u32, u32)>,
}

impl MemoryWarnings {
    /// Whether the user has a warning about pictures of `size`.
    fn has(&self, size: (u32, u32)) -> bool {
        self.given_at == Some(size)
    }

    fn give(&mut self, size: (u32, u32), path: &Path, warning: &str, progress: &dyn Progress) {
        if !self.has(size) {
            warn_of_memory(path, warning, progress);
            self.given_at = Some(size);
        }
    }
}

/// Who hears of the file at `path` while its frames are read.
struct Listener<'a> {
    path: &'a Path,
    progress: &'a dyn Progress,
    /// What to look for in the frame times, when it matters for the memory.
    close_frames: Option<CloseFrames>,
}

impl Listener<'_> {
    /// The analysis read the frame at `time`, and the frame at `next` comes after it. The warning comes
    /// before that one is read, because reading it takes the memory. It can come for nothing when the
    /// analysis then ends before that frame.
    fn analysed(&mut self, time: Timestamp, next: Option<Timestamp>) {
        if let (Some(close), Some(next)) = (&mut self.close_frames, next)
            && !close.found
            && close.shared_until.reaches(time, next)
        {
            close.found = true;
            if !close.told {
                warn_of_memory(self.path, &close.warning, self.progress);
            }
        }
    }
}

/// Two frames so close in time that a rule set stops reading the count of another one: from the first
/// such pair on, the analysis can need more memory than there is. Why this is not known at the start:
/// `docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.
struct CloseFrames {
    /// How close that is.
    shared_until: Interval,
    warning: String,
    /// Whether the user has the warning already.
    told: bool,
    /// Whether the file has such a pair.
    found: bool,
}

impl CloseFrames {
    /// `None` when no rule set reads the count of another one in `analyzer`, or when the memory is enough
    /// anyway, with `beside` bytes that no estimate counts. `rate_factor` is that of [`memory_fit_with`].
    fn of(
        check: &Check,
        analyzer: &ParallelAnalyzer,
        info: &VideoInfo,
        rate_factor: u64,
        beside: u64,
        available_memory: Option<u64>,
    ) -> Option<Self> {
        let shared_until = analyzer.shares_a_count_until()?;
        let merging = check
            .rule_sets
            .iter()
            .find(|rule_set| rule_set.luminance_flash.merge_interval == Some(shared_until))?;
        let allowed = allowed_memory(check, available_memory)?;
        let rate = frames_per_second(info, rate_factor);
        let planned = planned(check, info.shown_size(), rate);
        let warning = memory::close_frames_warning(
            &planned,
            merging.short_name,
            beside,
            allowed,
            check.names,
        )?;
        Some(Self {
            shared_until,
            warning,
            told: false,
            found: false,
        })
    }

    /// The same for the fields of a file whose frames had `frames`: one warning about close frames is
    /// enough, also when the fields would give other figures.
    fn after(self, frames: &memory::Fit) -> Self {
        Self {
            told: *frames != memory::Fit::Enough,
            ..self
        }
    }
}

/// The warning that the analysis of the fields may not fit in memory, unless the frames gave the
/// same words already: the user reads each warning once.
fn field_memory_warning<'fit>(
    frames: &memory::Fit,
    fields: &'fit memory::Fit,
) -> Option<&'fit str> {
    match fields {
        memory::Fit::Perhaps(warning) if fields != frames => Some(warning),
        _ => None,
    }
}

/// What came of measuring the fields of an interlaced file.
enum FieldMeasurement {
    /// The file is not interlaced: the frames as decoded are the only measurement.
    NotInterlaced,
    /// The fields of the interlaced file were not measured: why. The field model refused the
    /// first pictures, the analysis of the fields, at twice the frame rate, would not fit in
    /// memory, or the model stopped before the time range.
    NotMeasured(String),
    /// The fields were measured, from the start.
    Measured(Box<Fields>),
}

/// The measurement of the fields of an interlaced file.
struct Fields {
    container_order: Option<FieldOrder>,
    /// What the rule sets say of the fields in all [`Self::readings`] together.
    entries: Vec<Entry>,
    /// Each reading of the fields, in the order in which their failures are listed.
    readings: Vec<FieldReading>,
    decoded: Decoded,
    notes: Notes,
    found: colours::Found,
    state: PresentationState,
    /// Where and why the model stopped before the end, when it did.
    stopped: Option<report::FieldsStopped>,
}

/// One reading of the fields.
struct FieldReading {
    /// How the file was read.
    options: Options,
    entries: Vec<Entry>,
    /// How many failures the readings before it list for each rule set of [`Self::entries`].
    before: Vec<usize>,
}

impl Fields {
    /// Whether `other`, another reading of the fields, has the same fields, the same changes of the
    /// colours and the same end. `found` is what this one has to be compared with.
    fn are_those_of(&self, other: &Self, found: &colours::Found) -> bool {
        self.state.samples == other.state.samples
            && self.state.source_pictures == other.state.source_pictures
            && self.state.field_order == other.state.field_order
            && self.state.interval_origin == other.state.interval_origin
            && self.stopped == other.stopped
            && found.has_the_changes_of(&other.found)
    }
}

impl FieldMeasurement {
    /// What the summary says about the fields.
    fn notices(&self) -> Vec<String> {
        match self {
            Self::NotInterlaced | Self::NotMeasured(_) => self.incomplete().into_iter().collect(),
            Self::Measured(_) => std::iter::once(format!(
                "Measured on the frames as decoded and on the fields, each on its own; a rule set \
                 fails when either fails. {}",
                crate::presentation::ASSUMPTION
            ))
            .chain(self.incomplete())
            .collect(),
        }
    }

    /// Why the fields of an interlaced file were not measured, or not to the end.
    fn incomplete(&self) -> Option<String> {
        match self {
            Self::NotInterlaced => None,
            Self::NotMeasured(reason) => Some(format!("The fields were not measured: {reason}.")),
            Self::Measured(fields) => fields.stopped.as_ref().map(|stopped| {
                format!(
                    "The fields were measured up to {} only, where the model stopped: {}.",
                    stopped.at.in_words(),
                    stopped.reason
                )
            }),
        }
    }
}

/// Fails where another reading of the file did not find what the `first` one did. One report joins the
/// two, so each has to hold every frame and every change of the colours.
fn check_the_same_frames(
    path: &Path,
    first: &colours::Found,
    again: &MeasuredAgain,
) -> Result<(), NoVerdict> {
    let other = colours::Found::in_reading(&again.analysis, again.colours.as_ref());
    if other.frames != first.frames {
        return Err(NoVerdict::unfinished(
            path,
            format!(
                "it gave {} frames when it was read first and {} when it was read again",
                first.frames, other.frames
            ),
        ));
    }
    if first.has_the_changes_of(&other) {
        Ok(())
    } else {
        Err(NoVerdict::unfinished(
            path,
            "its colours changed at other times when it was read again",
        ))
    }
}

/// The frames of a file measured another time.
struct MeasuredAgain {
    /// How the file was read.
    options: Options,
    analysis: Analysis,
    /// The parts of a video whose colours change.
    colours: Option<colours::Parts>,
    clock: Clock,
    /// What the rule sets measured again say.
    entries: Vec<Entry>,
}

/// Measures the frames of the file as `options` read them, under the rule sets of `check` and over its
/// time range. `stage` is what the progress line says meanwhile. The first pass decoded these pictures,
/// so an error here is not the file's fault.
fn measure_again(
    check: &Check,
    options: Options,
    info: &VideoInfo,
    progress: &dyn Progress,
    available_memory: Option<u64>,
    stage: &'static str,
) -> Result<MeasuredAgain, NoVerdict> {
    let path = &check.file;
    let mut video = PresentedVideo::open_with(path, &options, Presentation::StoredPictures)
        .map_err(|error| NoVerdict::unfinished(path, error))?;
    let first = match video.next() {
        Some(Ok(frame)) => frame,
        Some(Err(error)) => return Err(NoVerdict::unfinished(path, error)),
        None => return Err(NoVerdict::unfinished(path, "the file has no frames")),
    };
    let (mut analyzer, mut pictures, frames_ahead) =
        analyzer_for_with(check, *first.format(), info, false, 1, available_memory)
            .map_err(|error| NoVerdict::analysis(path, &error))?;
    let limited = check.limited();
    progress.pass(stage, expected_frames(info, limited), 90);
    let mut listener = Listener {
        path,
        progress,
        close_frames: None,
    };
    let read = decode(
        video,
        first,
        &mut analyzer,
        &mut listener,
        &mut pictures,
        frames_ahead,
    )?;
    if let Some(error) = read.refused {
        return Err(NoVerdict::unfinished(path, error));
    }
    let mut analysis = read
        .decoded
        .finish(analyzer)
        .map_err(|error| NoVerdict::analysis(path, &error))?
        .expect("an analysis on one thread measures patterns in full detail");
    if let Some(parts) = &read.colours {
        parts.keep_own(&mut analysis);
    }
    let clock = read.decoded.clock;
    let entries = mapping::entries(
        &analysis,
        clock,
        &every_interpretation(info, &read.notes, &options, clock, read.colours.as_ref()),
        check.time_range.and_then(TimeRange::to),
    )
    .map_err(NoVerdict::run)?;
    Ok(MeasuredAgain {
        options,
        analysis,
        colours: read.colours,
        clock,
        entries,
    })
}

/// What the decoder had to decide for the frames, as each result of the report lists it.
fn every_interpretation(
    info: &VideoInfo,
    notes: &Notes,
    options: &Options,
    clock: Clock,
    colours: Option<&colours::Parts>,
) -> Vec<report::Interpretation> {
    let mut decided = decoder::interpretations(info, notes, options, clock);
    decided.extend(colours.and_then(|parts| parts.interpretation(clock)));
    decided
}

/// The readings after the first, whose rule sets are those of `measured` and which read the file as
/// `options` say, each with what the progress line says meanwhile. `other` has the rule sets that need the
/// pictures in other frames. In a video whose colours change, both are repeated in each other colour
/// description.
fn further_readings(
    measured: &Check,
    options: &Options,
    other: Option<shapes::Reading>,
    info: &VideoInfo,
    colours: Option<&colours::Parts>,
) -> Vec<(shapes::Reading, &'static str)> {
    let descriptions = colours.map_or_else(Vec::new, |parts| parts.others(info.format.colour));
    let in_colours = |colour, rule_sets: &[RuleSet], options: &Options| {
        let reading = shapes::Reading {
            rule_sets: rule_sets.to_vec(),
            options: Options {
                colours: Some(colour),
                ..options.clone()
            },
        };
        (reading, "analysing in the colours of another part")
    };
    let mut readings: Vec<_> = descriptions
        .into_iter()
        .flat_map(|colour| {
            let first = in_colours(colour, &measured.rule_sets, options);
            let second = other
                .as_ref()
                .map(|other| in_colours(colour, &other.rule_sets, &other.options));
            std::iter::once(first).chain(second)
        })
        .collect();
    if let Some(mut other) = other {
        // It names the colours of the first picture too, so its stills are never read with a seek past the
        // headers of a part.
        other.options.colours = colours.map(|_| info.format.colour);
        readings.insert(0, (other, "analysing each shape as the screen shows it"));
    }
    readings
}

/// `stated`, what the rule sets of `check` say of the file with the file's own transfer function,
/// together with what they say of it on each other display it is measured on. Each of those readings has to
/// find what the first one `found`.
fn on_every_display(
    check: &Check,
    options: &Options,
    info: &VideoInfo,
    progress: &dyn Progress,
    available_memory: Option<u64>,
    found: &colours::Found,
    stated: Vec<Entry>,
) -> Result<Vec<Entry>, NoVerdict> {
    let transfer = info.format.colour.transfer;
    let displays = displays::other_displays(transfer, info.png_gamma_tag);
    let mut others = Vec::new();
    for (at, &display) in displays.iter().enumerate() {
        let rule_sets =
            displays::measured_again(&check.rule_sets, transfer, &displays[..at], display);
        // A rule set can have one model for both displays.
        if rule_sets.is_empty() {
            continue;
        }
        let again = check.of_the_same_frames(rule_sets);
        let options = Options {
            transfer: Some(display),
            ..options.clone()
        };
        let stage = displays::pass_label(display);
        let measured = measure_again(&again, options, info, progress, available_memory, stage)?;
        check_the_same_frames(&check.file, &found.on_display(display), &measured)?;
        others.push(measured.entries);
    }
    if others.is_empty() {
        return Ok(stated);
    }
    displays::combined(&stated, &others).map_err(NoVerdict::run)
}

/// Measures the file as `reading` reads it, on every display, over the time range of `check`. `stage` is
/// what the progress line says meanwhile.
fn measure_reading(
    check: &Check,
    reading: shapes::Reading,
    info: &VideoInfo,
    progress: &dyn Progress,
    available_memory: Option<u64>,
    stage: &'static str,
) -> Result<MeasuredAgain, NoVerdict> {
    let check = check.of_the_same_frames(reading.rule_sets);
    let mut measured = measure_again(
        &check,
        reading.options,
        info,
        progress,
        available_memory,
        stage,
    )?;
    let stated = std::mem::take(&mut measured.entries);
    let found = colours::Found::in_reading(&measured.analysis, measured.colours.as_ref());
    measured.entries = on_every_display(
        &check,
        &measured.options,
        info,
        progress,
        available_memory,
        &found,
        stated,
    )?;
    Ok(measured)
}

/// Measures the fields of the interlaced file, each shown on its own as the spatial-bob-repeat model
/// reconstructs it, over the time range of `check`, in each of `readings`. A file the model
/// does not admit from its first pictures on is not measured, and the result says why. Where the
/// model stops later, the fields before that point keep what they found.
fn measure_fields<'a>(
    check: &Check,
    readings: impl IntoIterator<Item = &'a shapes::Reading>,
    info: &VideoInfo,
    progress: &dyn Progress,
    frames_fit: &memory::Fit,
    available_memory: Option<u64>,
) -> Result<FieldMeasurement, NoVerdict> {
    let mut first: Option<Box<Fields>> = None;
    for reading in readings {
        let fit = first.is_none().then_some(frames_fit);
        let measured = measure_fields_read(check, reading, info, progress, fit, available_memory)?;
        let Some(fields) = &mut first else {
            match measured {
                FieldMeasurement::Measured(measured) => first = Some(measured),
                other => return Ok(other),
            }
            continue;
        };
        // One presentation record maps the failures of every reading back to source fields.
        let FieldMeasurement::Measured(other) = measured else {
            return Err(NoVerdict::run(
                "another reading of the file could not measure the same fields",
            ));
        };
        if !fields.are_those_of(&other, &fields.found) {
            return Err(NoVerdict::run("the readings measured different fields"));
        }
        for mut reading in other.readings {
            reading.before = shapes::listed_before(&fields.entries, &reading.entries);
            let listed = std::mem::take(&mut fields.entries);
            fields.entries = shapes::joined(&check.rule_sets, listed, &reading.entries)
                .map_err(NoVerdict::run)?;
            fields.readings.push(reading);
        }
    }
    Ok(first.map_or(FieldMeasurement::NotInterlaced, FieldMeasurement::Measured))
}

/// Measures the fields in one reading, on each display the frames are measured on.
fn measure_fields_read(
    check: &Check,
    reading: &shapes::Reading,
    info: &VideoInfo,
    progress: &dyn Progress,
    frames_fit: Option<&memory::Fit>,
    available_memory: Option<u64>,
) -> Result<FieldMeasurement, NoVerdict> {
    let mut measurement =
        measure_fields_on_display(check, reading, info, progress, frames_fit, available_memory)?;
    let FieldMeasurement::Measured(fields) = &mut measurement else {
        return Ok(measurement);
    };
    let stated = info.format.colour.transfer;
    let displays = displays::other_displays(stated, info.png_gamma_tag);
    let mut others = Vec::new();
    for (at, &display) in displays.iter().enumerate() {
        let rule_sets =
            displays::measured_again(&reading.rule_sets, stated, &displays[..at], display);
        if rule_sets.is_empty() {
            continue;
        }
        let again = shapes::Reading {
            rule_sets,
            options: Options {
                transfer: Some(display),
                ..reading.options.clone()
            },
        };
        let second =
            measure_fields_on_display(check, &again, info, progress, None, available_memory)?;
        // One presentation record maps every display's failures back to source fields.
        let FieldMeasurement::Measured(other) = second else {
            return Err(NoVerdict::run(
                "the second display could not measure the same fields",
            ));
        };
        if !fields.are_those_of(&other, &fields.found.on_display(display)) {
            return Err(NoVerdict::run("the displays measured different fields"));
        }
        others.push(other.entries);
    }
    if !others.is_empty() {
        fields.entries = displays::combined(&fields.entries, &others).map_err(NoVerdict::run)?;
    }
    fields.readings = vec![FieldReading {
        options: reading.options.clone(),
        entries: fields.entries.clone(),
        before: vec![0; fields.entries.len()],
    }];
    Ok(measurement)
}

/// The first display checks the full set of rules and reports any extra memory the fields need.
/// Each later display runs separately with only the rules whose photometric model changes. The time
/// range has the margins that every rule set of `every_rule_set_of` needs, so that all readings have the
/// same fields.
fn measure_fields_on_display(
    every_rule_set_of: &Check,
    reading: &shapes::Reading,
    info: &VideoInfo,
    progress: &dyn Progress,
    frames_fit: Option<&memory::Fit>,
    available_memory: Option<u64>,
) -> Result<FieldMeasurement, NoVerdict> {
    let check = &every_rule_set_of.of_the_same_frames(reading.rule_sets.clone());
    let (path, options) = (check.file.as_path(), &reading.options);
    let (video, first) = match first_field(path, options)? {
        Ok(opened) => opened,
        Err(why) => return Ok(FieldMeasurement::NotMeasured(why)),
    };
    let fields_fit = memory_fit_with(check, info, 2, available_memory);
    if let memory::Fit::Short(short) = fields_fit {
        return Ok(FieldMeasurement::NotMeasured(short));
    }
    if let Some(warning) = frames_fit.and_then(|fit| field_memory_warning(fit, &fields_fit)) {
        warn_of_memory(path, warning, progress);
    }
    let (mut analyzer, mut pictures, frames_ahead) =
        analyzer_for_with(check, *first.format(), info, false, 1, available_memory)
            .map_err(|error| NoVerdict::analysis(path, &error))?;
    let limited = check.limited();
    let fields = expected_frames(info, limited).and_then(|n| n.checked_mul(2));
    progress.pass("analysing fields", fields, 93);
    let container_order = video.container_field_order();
    let close_frames = match (&fields_fit, frames_fit) {
        (memory::Fit::Enough, Some(frames_fit)) => {
            CloseFrames::of(check, &analyzer, info, 2, 0, available_memory)
                .map(|close| close.after(frames_fit))
        }
        _ => None,
    };
    let mut listener = Listener {
        path,
        progress,
        close_frames,
    };
    let read = decode(
        video,
        first,
        &mut analyzer,
        &mut listener,
        &mut pictures,
        frames_ahead,
    )?;
    let state = field_state(read.presentation)?;
    if read.offers_one_frame {
        return Ok(FieldMeasurement::NotMeasured(
            "the field model gave one picture only".to_owned(),
        ));
    }
    let stopped = match read.refused {
        None => None,
        Some(error) if !model_refusal(&error) => return Err(NoVerdict::decoding(path, &error)),
        Some(error) => Some(field_stop(
            read.decoded.clock,
            read.decoded.end,
            refusal_words(&error),
        )?),
    };
    let finished = read.decoded.finish(analyzer).map(|analysis| {
        analysis.expect("an analysis of the fields measures patterns in full detail")
    });
    let mut analysis = match (finished, &stopped) {
        (Ok(analysis), _) => analysis,
        // The frames of the range give the verdict; the fields of it were never read.
        (Err(AnalysisError::NoFrameInTheTimeRange), Some(stopped)) => {
            return Ok(FieldMeasurement::NotMeasured(format!(
                "the model stopped at {}, before the time range: {}",
                stopped.at.in_words(),
                stopped.reason
            )));
        }
        (Err(error), _) => return Err(NoVerdict::analysis(path, &error)),
    };
    if let Some(parts) = &read.colours {
        parts.keep_own(&mut analysis);
    }
    let clock = read.decoded.clock;
    let entries = mapping::entries(
        &analysis,
        clock,
        &every_interpretation(info, &read.notes, options, clock, read.colours.as_ref()),
        check.time_range.and_then(TimeRange::to),
    )
    .map_err(NoVerdict::run)?;
    Ok(FieldMeasurement::Measured(Box::new(Fields {
        container_order,
        entries,
        readings: Vec::new(),
        decoded: read.decoded,
        found: colours::Found::in_reading(&analysis, read.colours.as_ref()),
        notes: read.notes,
        state,
        stopped,
    })))
}

/// Opens the file for the field model and reads the first field, or says why the model measures none.
fn first_field(
    path: &Path,
    options: &Options,
) -> Result<Result<(PresentedVideo, Frame), String>, NoVerdict> {
    let mut video = PresentedVideo::open_with(path, options, Presentation::SpatialBobRepeat)
        .map_err(|error| NoVerdict::decoding(path, &PresentationDecodeError::Decode(error)))?;
    let first = match video.next() {
        Some(Ok(first)) => first,
        Some(Err(error)) if !model_refusal(&error) => {
            return Err(NoVerdict::decoding(path, &error));
        }
        Some(Err(error)) => return Ok(Err(refusal_words(&error))),
        None => return Ok(Err("the field model found no picture".to_owned())),
    };
    // A model that splits no picture into fields measures the frames again and checks no field.
    if video
        .state()
        .is_none_or(|state| state.field_order == FieldOrder::Progressive)
    {
        return Ok(Err(
            "the first picture is progressive, and the field model measures the fields from the \
             first picture on"
                .to_owned(),
        ));
    }
    Ok(Ok((video, first)))
}

fn field_state(state: Option<PresentationState>) -> Result<PresentationState, NoVerdict> {
    state.ok_or_else(|| {
        NoVerdict::run("the field check did not record how it reconstructed the pictures")
    })
}

fn field_stop(
    clock: Clock,
    end: Option<Seconds>,
    reason: String,
) -> Result<report::FieldsStopped, NoVerdict> {
    let end = end.ok_or_else(|| NoVerdict::run("the field check has no recorded end time"))?;
    Ok(report::FieldsStopped {
        at: clock.at(end),
        reason,
    })
}

/// Whether `error` is the field model refusing a picture it cannot prove, which leaves the
/// fields unmeasured from there on, rather than a file the decoder cannot read, which gives no
/// verdict as it does for the frames.
const fn model_refusal(error: &PresentationDecodeError) -> bool {
    matches!(
        error,
        PresentationDecodeError::UnprovedSource(_)
            | PresentationDecodeError::TurnsProgressive
            | PresentationDecodeError::Prepare(_)
    )
}

/// Why the field model refused a picture, in the words of the summary: the condition the file
/// does not show and what showed it.
fn refusal_words(error: &PresentationDecodeError) -> String {
    match error {
        PresentationDecodeError::UnprovedSource(why) => why.to_string(),
        other => with_causes(other),
    }
}

/// Each rule set's entry for an interlaced file measured as `frames` and as `fields`: the
/// failures of the frames, then those of the fields, with their still frames in the same order.
fn both_ways(frames: &[Entry], fields: &[Entry]) -> Result<Vec<Entry>, NoVerdict> {
    if frames.len() != fields.len() {
        return Err(NoVerdict::run(format!(
            "the frame and field checks used different numbers of rule sets, {} for frames and {} for fields",
            frames.len(),
            fields.len()
        )));
    }
    frames
        .iter()
        .zip(fields)
        .map(|(frames, fields)| {
            Ok(Entry {
                result: report::RuleSetResult::measured_both_ways(
                    frames.result.clone(),
                    fields.result.clone(),
                )
                .map_err(|error| NoVerdict::run(format!("the report is inconsistent: {error}")))?,
                stills: frames
                    .stills
                    .iter()
                    .chain(&fields.stills)
                    .copied()
                    .collect(),
            })
        })
        .collect()
}

/// What the summary says of the file besides the verdicts: other video streams, slots of the
/// frame rate that hold no frame, and a format that states no length.
fn notices(
    info: &VideoInfo,
    empty_frame_slots: Option<report::EmptyFrameSlots>,
    unstated_length: Option<report::UnstatedLength>,
) -> Vec<String> {
    decoder::several_streams_notice(info)
        .into_iter()
        .chain(empty_frame_slots.map(|slots| slots.in_words()))
        .chain(unstated_length.map(|unstated| unstated.in_words()))
        .collect()
}

/// Reads the frames of `path` at `stretches`, positions from 0 and inclusive, again for the
/// analysis's detailed pattern replay. Returns `true` when every requested frame was delivered
/// (or the analyzer requested an early retry) and `false` on open failure, failed skipping or
/// premature EOF so the caller stops retrying and falls back to full analysis.
fn replay(
    path: &Path,
    options: &Options,
    stretches: &[(u64, u64)],
    progress: &dyn Progress,
    analyzer: &mut ParallelAnalyzer,
    pictures: &mut stills::Pictures,
    frames_ahead: usize,
) -> bool {
    let Some(&(_, last)) = stretches.last() else {
        return true;
    };
    let timestamps = analyzer.replay_stretch_timestamps(stretches);
    let Ok(mut video) = PresentedVideo::open_with(path, options, Presentation::StoredPictures)
    else {
        return false;
    };
    let replay_path = path.to_path_buf();
    let replay_options = options.clone();
    thread::scope(|scope| {
        let (sender, frames) = mpsc::sync_channel(frames_ahead);
        let reading = scope.spawn(move || -> bool {
            const SEEK_THRESHOLD: u64 = 250;
            let mut can_seek = true;
            let mut position = 0_u64;
            for (stretch_idx, &(first, end)) in stretches.iter().enumerate() {
                let mut sought_frame = None;
                if can_seek
                    && first.saturating_sub(position) >= SEEK_THRESHOLD
                    && let Some(target) = timestamps.get(stretch_idx).copied().flatten()
                {
                    if let Some(frame) = video.seek_replay_to(target) {
                        position = first;
                        sought_frame = Some(frame);
                    } else {
                        can_seek = false;
                        let Ok(fresh) = PresentedVideo::open_with(
                            &replay_path,
                            &replay_options,
                            Presentation::StoredPictures,
                        ) else {
                            return false;
                        };
                        video = fresh;
                        position = 0;
                    }
                }
                while position < first {
                    if !video.skip_replay_picture() {
                        return false;
                    }
                    position += 1;
                }
                if let Some(frame) = sought_frame {
                    if sender.send((position, frame)).is_err() {
                        return true;
                    }
                    position += 1;
                }
                while position <= end {
                    let Some(Ok(frame)) = video.next() else {
                        return false;
                    };
                    if sender.send((position, frame)).is_err() {
                        return true;
                    }
                    position += 1;
                }
            }
            true
        });
        // The next frame settles the preceding one. At end of file the
        // final call also measures the last picture itself.
        let mut previous: Option<(u64, Frame)> = None;
        let mut stopped_for_retry = false;
        let mut reached_last = false;
        for (position, frame) in frames {
            analyzer.replay(position, &frame);
            progress.frame();
            if analyzer.replay_needs_retry() {
                stopped_for_retry = true;
                break;
            }
            if let Some((index, before)) = previous.take()
                && analyzer.pattern_started_at(index)
            {
                pictures.capture_arc(index, Arc::new(before));
            }
            if position == last {
                reached_last = true;
                if analyzer.pattern_started_at(position) {
                    pictures.capture_arc(position, Arc::new(frame));
                    break;
                }
            }
            previous = Some((position, frame));
        }
        let reader_ok = reading
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        reader_ok && (stopped_for_retry || reached_last)
    })
}

/// What decoding the file gave besides the frames.
struct Decoded {
    /// Time from the first frame.
    clock: Clock,
    /// Where the file ends, or `None` when decoding stopped after a time range.
    end: Option<Seconds>,
    /// When the last frame stops being shown, where the file states it and decoding reached it.
    last_frame_ends: Option<Timestamp>,
    /// When the first frame the analysis read starts, the first frame of the file unless a time
    /// range skipped frames before its margin.
    read_from: Seconds,
}

impl Decoded {
    /// Ends the analysis with the last frame shown as long as the file says. After a time range
    /// stopped the run, the analysis ends it at the end of the margin after the range
    /// (`docs/adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md`).
    /// Gives `None` when pattern bounds stayed inconclusive after the replay.
    fn finish(&self, analyzer: ParallelAnalyzer) -> Result<Option<Analysis>, AnalysisError> {
        analyzer.finish(self.last_frame_ends)
    }

    /// The time range `range`, read with `margins`, as the report states it. Without --to the
    /// range runs to the end of the file, which decoding then reached, and a --to after that
    /// end is stated as the end.
    fn stated(
        &self,
        range: TimeRange,
        margins: Margins,
        from_counts_frames: bool,
    ) -> report::TimeRange {
        time_range::stated(
            range,
            margins,
            self.read_from,
            self.end,
            self.clock,
            from_counts_frames,
        )
    }
}

/// Decodes `video` on a thread of its own and offers its frames to `analyzer` on this one as they
/// come, until the file ends, a frame can't be read, or the analysis has read the margin after
/// its time range. Gives back what the decoder had to decide for the frames it read. When the
/// analysis stops early, the decoder stops at its next frame.
fn decode(
    mut video: PresentedVideo,
    first: Frame,
    analyzer: &mut ParallelAnalyzer,
    listener: &mut Listener<'_>,
    pictures: &mut stills::Pictures,
    frames_ahead: usize,
) -> Result<Read, NoVerdict> {
    let path = listener.path;
    let mut notes_so_far = Notes::default();
    let mut presentation = video.state();
    let map_frame_at = pictures.map_frame_at;
    let (offered, decoding) = thread::scope(|scope| {
        let (sender, decoded) = mpsc::sync_channel(frames_ahead);
        let decoding = scope.spawn(move || {
            while let Some(frame) = video.next() {
                if sender.send((frame, video.notes(), video.state())).is_err() {
                    break;
                }
            }
            video
        });
        let frames =
            std::iter::once(Ok(first)).chain(decoded.iter().map(|(frame, notes, state)| {
                notes_so_far = notes;
                presentation = state;
                frame
            }));
        analyzer.release_flash_on_feed_end();
        let offered = analyzer
            .feed_with_arc_pictures(
                |worker| offer(frames, worker, map_frame_at, listener),
                |position, frame| pictures.capture_arc(position, frame),
            )
            .map_err(|error| NoVerdict::analysis(path, &error))
            .and_then(|offered| offered);
        drop(decoded);
        (offered, decoding.join())
    });
    // A panic of the decoding thread goes on here, where the command catches it.
    let video = decoding.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    let offers = offered?;
    // A run that stopped after its time range reports the notes up to the frame after the last
    // one offered, as far as the analysis read. The decoding thread may have read a few frames
    // further, a number that depends on timing.
    let notes = if offers.stopped {
        notes_so_far
    } else {
        video.notes()
    };
    if let Some(state) = presentation.as_mut() {
        state.samples = offers.frames_offered;
        state.source_pictures = match state.field_order {
            seizurecheck_core::frame::FieldOrder::Progressive => state.samples,
            _ => state.samples.div_ceil(2),
        };
    }
    Ok(Read {
        colours: colours::Parts::of(
            &video.colour_parts(),
            (offers.first_read.unwrap_or(offers.first), offers.last),
            video.info().format.colour,
        ),
        decoded: offers.decoded(
            video.end(),
            mapping::Grid::of(&notes, video.info().start_timecode.as_ref()),
            notes.first_pass_end,
        )?,
        notes,
        presentation,
        offers_one_frame: offers.frames_offered < 2 && !offers.stopped,
        refused: offers.refused,
        map_frame: offers.map_frame,
    })
}

/// What reading a file gave.
struct Read {
    decoded: Decoded,
    notes: Notes,
    /// The parts of a video whose colours change, among the frames the analysis read.
    colours: Option<colours::Parts>,
    /// The state of the field model, when it prepared the frames.
    presentation: Option<PresentationState>,
    /// Whether the analysis was offered a single frame, which is no video.
    offers_one_frame: bool,
    /// The error that ended reading before the end, after the frames offered.
    refused: Option<PresentationDecodeError>,
    map_frame: Option<KeptFrame>,
}

/// What offering the frames of the file to the analysis found.
struct Offers {
    frames_offered: u64,
    first: Timestamp,
    /// The first frame the analysis read, unless a time range skipped every frame.
    first_read: Option<Timestamp>,
    last: Timestamp,
    /// Whether the analysis stopped after the margin of its time range.
    stopped: bool,
    /// The error of the frame after the last one offered, when reading ended with one.
    refused: Option<PresentationDecodeError>,
    /// The frame kept for the flash maps.
    map_frame: Option<KeptFrame>,
}

impl Offers {
    /// What decoding gave, for a file whose decoder says it ends at `stated_end`, if it says,
    /// whose frames hold the frame rate of `grid`, if they hold one, and whose first pass ends at
    /// `first_pass_end`, if it is an animated image that was repeated.
    fn decoded(
        &self,
        stated_end: Option<Timestamp>,
        grid: Option<mapping::Grid>,
        first_pass_end: Option<Timestamp>,
    ) -> Result<Decoded, NoVerdict> {
        let clock = Clock {
            first: self.first,
            grid,
            pass: None,
        };
        let pass = first_pass_end
            .map(|end| clock.seconds(end))
            .transpose()
            .map_err(NoVerdict::run)?;
        let clock = Clock { pass, ..clock };
        let read_from = clock
            .seconds(self.first_read.unwrap_or(self.first))
            .map_err(NoVerdict::run)?;
        let end = if self.stopped {
            None
        } else {
            Some(
                clock
                    .seconds(stated_end.unwrap_or(self.last))
                    .map_err(NoVerdict::run)?,
            )
        };
        Ok(Decoded {
            clock,
            end,
            last_frame_ends: if self.stopped { None } else { stated_end },
            read_from,
        })
    }
}

/// Offers each of `frames` to `analyzer`, with the timestamp of the frame after it, until the
/// frames end or the analysis has read the margin after its time range. Keeps the frame at
/// `map_frame_at` for the flash maps, or one near the start of what was analysed when that one
/// was not.
fn offer(
    frames: impl Iterator<Item = Result<Frame, PresentationDecodeError>>,
    worker: &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
    map_frame_at: Option<u64>,
    listener: &mut Listener<'_>,
) -> Result<Offers, NoVerdict> {
    let (path, progress) = (listener.path, listener.progress);
    let mut map_frame = None;
    let mut first = None;
    let mut first_read = None;
    let mut last = None;
    let mut frames_offered: u64 = 0;
    let mut frames_analysed: u64 = 0;
    let mut stopped = false;
    let mut refused = None;
    let mut frames_left = frames.peekable();
    while let Some(frame) = frames_left.next() {
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) => {
                refused = Some(error);
                break;
            }
        };
        // A frame that can't be decoded ends the run on the next turn of the loop.
        let next = frames_left
            .peek()
            .and_then(|next| next.as_ref().ok())
            .map(Frame::timestamp);
        let timestamp = frame.timestamp();
        first.get_or_insert(timestamp);
        // The frame rate a file states can put `at` outside the frames analysed. Then the maps
        // take the first frame of the file if it was analysed, and otherwise the second frame
        // analysed: that the first one is analysed is known only after it is given away.
        let kept = map_frame_at
            .filter(|at| match frames_analysed {
                0 => frames_offered == 0,
                1 => frames_offered > 1 || *at == 1,
                _ => frames_offered == *at,
            })
            .map(|_| KeptFrame::of(&frame));
        let offered = worker(frame, next).map_err(|error| NoVerdict::analysis(path, &error))?;
        if offered == Offered::Ended {
            // The decoder met that picture before it gave the last ones of the range, and then what those
            // say about the file is missing.
            refused = frames_left
                .next_if(|next| {
                    matches!(
                        next,
                        Err(PresentationDecodeError::Decode(
                            DecodeError::TooManyPixels { .. }
                        ))
                    )
                })
                .and_then(Result::err);
            stopped = refused.is_none();
            break;
        }
        map_frame = kept.or(map_frame);
        if offered == Offered::Analysed {
            listener.analysed(timestamp, next);
            first_read.get_or_insert(timestamp);
            frames_analysed += 1;
        }
        last = Some(timestamp);
        frames_offered += 1;
        progress.frame();
    }
    let (Some(first), Some(last)) = (first, last) else {
        return Err(NoVerdict::refused(path, "the file has no frames"));
    };
    Ok(Offers {
        frames_offered,
        first,
        first_read,
        last,
        stopped,
        refused,
        map_frame,
    })
}

/// The still frames of the readings `again` after the first one, each read as that reading was, and
/// whether they want any.
fn stills_read_again(
    again: &[(MeasuredAgain, Vec<usize>)],
    source: &marks::Source,
    waiting: &WaitingPictures,
    progress: &dyn Progress,
) -> Result<(Vec<EncodedStill>, bool), NoVerdict> {
    let mut stills = Vec::new();
    let mut any_wanted = false;
    for (other, before) in again {
        let wanted = wanted_stills(&other.entries, before, other.clock).map_err(NoVerdict::run)?;
        any_wanted |= !wanted.is_empty();
        stills.extend(stills::read_encoded(
            source.path,
            &other.options,
            progress,
            None,
            &wanted,
            waiting.clone(),
            source.threads,
        )?);
    }
    Ok((stills, any_wanted))
}

/// The marks of the readings `again` after the first one.
fn marks_read_again(
    again: &[(MeasuredAgain, Vec<usize>)],
    source: &marks::Source,
    one_display: bool,
    progress: &dyn Progress,
) -> Vec<report::Mark> {
    let mut marks = Vec::new();
    for (other, before) in again {
        let source = marks::Source {
            options: &other.options,
            format: other.analysis.format,
            viewing_condition: other.analysis.viewing_condition,
            ..*source
        };
        marks.extend(
            marks::plan(&other.analysis, &other.entries, before, one_display)
                .carry_out(&source, progress),
        );
    }
    marks
}

/// The still frames of the failures of `entries`: the first frame of each failure and, when it
/// lasts more than one frame, its last frame after it, both outlined where its display focus,
/// its window, its flash area or its pattern is. Failures found in the fields follow those
/// `frames_before` found in the frames in each rule set's list. Why the last frame:
/// `docs/adr/0454-a-failure-shows-its-first-and-its-last-frame.md`.
fn wanted_stills(
    entries: &[Entry],
    before: &[usize],
    clock: Clock,
) -> Result<Vec<Wanted>, mapping::MappingError> {
    let mut wanted = Vec::new();
    for (entry, before) in entries.iter().zip(before) {
        for (index, still) in entry.stills.iter().enumerate() {
            for frame in frames_shown(still) {
                wanted.push(Wanted {
                    rule_set: entry.result.id.clone(),
                    failure: before + index,
                    frame,
                    time: clock.time(frame.timestamp)?,
                    outline: still.outline,
                });
            }
        }
    }
    Ok(wanted)
}

/// The frames the stills of a failure show: its first, and its last when that is another frame.
fn frames_shown(still: &mapping::StillOf) -> impl Iterator<Item = FrameTime> {
    let last = (still.end.frame != still.frame.frame).then_some(still.end);
    std::iter::once(still.frame).chain(last)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::path::PathBuf;

    use seizurecheck_decode::Backdrop;

    use super::{WaitingPictures, field_memory_warning, frames_shown};
    use crate::memory::{Fit, GIGABYTE};

    /// A check of a whole file on `threads`, under the rule set `id` or under every one.
    fn whole_file(id: Option<&str>, threads: usize) -> super::Check {
        let mut options = super::CheckOptions::default();
        options
            .rule_sets
            .retain(|rule_set| id.is_none_or(|id| rule_set.as_str() == id));
        options.threads = NonZeroUsize::new(threads).expect("positive thread count");
        super::Check::new(std::path::Path::new("video"), &options)
    }

    #[test]
    fn the_parallel_reserve_counts_only_workers_the_thread_budget_can_start() {
        assert_eq!(super::parallel_buffer_bytes(1, 6, 4), 2_688);
        assert_eq!(super::parallel_buffer_bytes(1, 6, 8), 3_840);
        assert_eq!(super::parallel_buffer_bytes(1, 6, 24), 4_992);
        assert_eq!(super::parallel_buffer_bytes(1, 1, 24), 832);
        assert_eq!(
            super::parallel_buffer_bytes(u64::MAX, usize::MAX, usize::MAX),
            u64::MAX
        );
    }

    #[test]
    fn the_frames_decoded_ahead_stay_within_their_bytes() {
        for (width, height, frames) in [
            (0, 0, 8),
            (1920, 1080, 8),
            (3840, 2160, 8),
            (4096, 2160, 8),
            // One row more than eight frames fit.
            (4096, 2161, 7),
            (7680, 4320, 2),
            (15_360, 8640, 1),
            (u64::from(u32::MAX), u64::from(u32::MAX), 1),
        ] {
            assert_eq!(
                super::default_frames_ahead(width * height),
                frames,
                "{width} by {height}"
            );
        }
    }

    #[test]
    fn more_frames_wait_for_the_analysis_where_they_fit() {
        let pixels = 7680 * 4320;
        let schedule = |parallel, threads, spare: u64| {
            let plan =
                super::plan_parallel_schedule(parallel, false, false, 1, threads, pixels, spare, 0);
            (plan.frames_ahead, plan.queue_capacity)
        };
        assert_eq!(schedule(false, 1, u64::MAX), (2, 16));
        assert_eq!(schedule(false, 4, u64::MAX), (2, 16));
        // 8 more frames of 6 bytes per pixel. The decoder never gets further ahead for them.
        let longer = pixels * 6 * 8;
        assert_eq!(schedule(true, 4, longer - 1), (2, 16));
        assert_eq!(schedule(true, 4, longer), (2, 24));
        assert_eq!(schedule(true, 3, longer), (2, 16));
    }

    #[test]
    fn the_small_parallel_pass_starts_a_little_above_the_estimate_for_two_close_frames() {
        let (mut format, mut info) = fixture_1080p25_info();
        let mut check = whole_file(None, 4);
        for (width, height, bytes) in [
            (1280, 720, 1_929_472_000),
            (1920, 1080, 4_141_312_000),
            (3840, 2160, 16_085_248_000),
        ] {
            (format.width, format.height) = (width, height);
            info.format = format;
            for (memory, queue) in [(bytes - 1, None), (bytes, Some(4))] {
                check.memory = Some(memory);
                let (analyzer, _) =
                    super::analyzer_for(&check, format, &info, true).expect("analyzer starts");
                assert_eq!(queue_of_bounds_pass(&analyzer), queue, "{width}, {memory}");
            }
        }
    }

    #[test]
    fn an_8k_video_is_set_up_with_the_shorter_queue() {
        let (mut format, mut info) = fixture_1080p25_info();
        let gib = 1024 * 1024 * 1024;
        for (width, height, ahead) in [(1920, 1080, 8), (7680, 4320, 2)] {
            (format.width, format.height) = (width, height);
            info.format = format;
            for (threads, bytes) in [(1, 64 * gib), (4, gib)] {
                let check = whole_file(Some("trace-2024"), threads);
                let (_, _, frames_ahead) =
                    super::analyzer_for_with(&check, format, &info, true, 1, Some(bytes))
                        .expect("analyzer builds");
                assert_eq!(frames_ahead, ahead, "{width} by {height} on {threads}");
            }
        }
    }

    #[test]
    fn the_decoders_of_a_check_hold_the_pictures_of_their_busiest_stage() {
        // One decoder thread holds the one picture that the estimates count.
        assert_eq!(super::pictures_in_decoding(24, 1), 0);
        // On 4 threads there is no parallel replay: 2 readers of stills with 2 threads each.
        assert_eq!(super::pictures_in_decoding(4, 2), 4);
        // Two replay readers with 4 threads, of which the last one left can open again with 8.
        assert_eq!(super::pictures_in_decoding(8, 2), 12);
        // Three of them on 24 threads: twice 4 and 8.
        assert_eq!(super::pictures_in_decoding(24, 5), 16);
        // After the analysis the replay readers are gone: 6 readers of stills with 2 threads.
        assert_eq!(super::pictures_in_decoding_for_stills(24, 1), 0);
        assert_eq!(super::pictures_in_decoding_for_stills(8, 2), 4);
        assert_eq!(super::pictures_in_decoding_for_stills(24, 5), 12);
    }

    #[test]
    fn the_pictures_that_wait_in_memory_leave_room_for_those_of_the_decoder_threads() {
        let left = |name: &str, decode_threads, left| {
            let info = fixture_info(name);
            let check = whole_file(Some("trace-2024"), 4);
            super::left_beside_the_decoders(&check, &info, decode_threads, left)
        };
        // Four pictures of 8 bytes on each of 128 pixels.
        let prores = "prores-4444-alpha.mov";
        assert_eq!(left(prores, 2, Some(10_000)), Some(5_904));
        assert_eq!(left(prores, 2, Some(4_095)), Some(0));
        assert_eq!(left(prores, 1, Some(10_000)), Some(10_000));
        assert_eq!(left(prores, 2, None), None);
        assert_eq!(left("h264-at-30.h264", 2, Some(10_000)), Some(10_000));
    }

    fn fixture_info(name: &str) -> super::VideoInfo {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media")
            .join(name);
        seizurecheck_decode::VideoFile::open(path)
            .expect("the fixture opens")
            .info()
            .clone()
    }

    #[test]
    fn every_further_reading_names_its_colours_where_they_change() {
        use seizurecheck_core::colour::{ColourDescription, Range};
        use seizurecheck_core::frame::{TimeBase, Timestamp};
        use seizurecheck_decode::ColourPart;

        let info = fixture_info("colour-changes.h264");
        let first = info.format.colour;
        let another = ColourDescription {
            range: Range::Full,
            ..first
        };
        let at = |pts| Timestamp {
            pts,
            time_base: TimeBase::new(1, 25).expect("a time base"),
        };
        let parts = [(first, 0), (another, 10)].map(|(colour, pts)| ColourPart {
            colour,
            first: at(pts),
        });
        let check = whole_file(None, 1);
        let other = || {
            Some(crate::shapes::Reading {
                rule_sets: check.rule_sets.clone(),
                options: super::Options::default(),
            })
        };
        let colours_of = |parts: Option<&super::colours::Parts>| -> Vec<_> {
            super::further_readings(&check, &super::Options::default(), other(), &info, parts)
                .into_iter()
                .map(|(reading, _)| reading.options.colours)
                .collect()
        };
        let parts = super::colours::Parts::of(&parts, (at(0), at(20)), first);
        assert_eq!(
            colours_of(parts.as_ref()),
            [Some(first), Some(another), Some(another)]
        );
        assert_eq!(colours_of(None), [None]);
    }

    #[test]
    fn prores_decodes_on_several_threads_only_when_their_pictures_fit_beside_the_analysis() {
        use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};

        let threads_with = |rule_set, info: &super::VideoInfo, memory| {
            let mut check = whole_file(Some(rule_set), 4);
            check.memory = Some(memory);
            super::decoder_threads(&check, info, true, 2, None)
        };

        // 160 MB, and 50 shared bytes, 190 for the rule set, 5 for its map and 4 pictures of 8
        // on each of 128 pixels.
        let prores = fixture_info("prores-4444-alpha.mov");
        assert_eq!((prores.format.width, prores.format.height), (16, 8));
        assert_eq!(threads_with("trace-2024", &prores, 160_035_456), 2);
        assert_eq!(threads_with("trace-2024", &prores, 160_035_455), 1);
        // On a stated screen the Trace proposal measures two more fields, 190 bytes each.
        let mut check = whole_file(Some("trace-2024"), 4);
        check.viewing_condition =
            ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(711))
                .expect("a screen and a distance");
        for (memory, threads) in [(160_084_096, 2), (160_084_095, 1)] {
            check.memory = Some(memory);
            assert_eq!(
                super::decoder_threads(&check, &prores, true, 2, None),
                threads
            );
        }
        // The estimate counts the pictures of the other codecs already.
        assert_eq!(
            threads_with("trace-2024", &fixture_info("h264-at-30.h264"), 1),
            2
        );
        // A system that does not say what it has.
        let check = whole_file(Some("trace-2024"), 4);
        assert_eq!(super::decoder_threads(&check, &prores, true, 2, None), 2);

        // The fields of video with 50 pictures a second come at 100, and above 60 the estimate grows
        // by 4 bytes per pixel for each.
        let mut interlaced = fixture_info("prores-field-patch-tff.mov");
        interlaced.frame_rate = Some(seizurecheck_decode::Rational {
            numerator: 50,
            denominator: 1,
        });
        let mut progressive = interlaced.clone();
        progressive.format.field_order = super::FieldOrder::Progressive;
        let (width, height) = interlaced.shown_size();
        let pixels = u64::from(width) * u64::from(height);
        let progressive_needs = 160_000_000 + (50 + 190 + 5 + 4 * 8) * pixels;
        assert_eq!(
            threads_with("trace-2024", &progressive, progressive_needs),
            2
        );
        assert_eq!(
            threads_with("trace-2024", &progressive, progressive_needs - 1),
            1
        );
        let interlaced_needs = progressive_needs + 160 * pixels;
        assert_eq!(threads_with("trace-2024", &interlaced, interlaced_needs), 2);
        assert_eq!(
            threads_with("trace-2024", &interlaced, interlaced_needs - 1),
            1
        );
    }

    /// Notes whether a check started again because of an error on several decoder threads.
    #[derive(Default)]
    struct Restarts(std::sync::atomic::AtomicBool);

    impl super::Progress for Restarts {
        fn step(&self, stage: &str, _percent: u64) {
            if stage == "retrying with one decoder thread" {
                self.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    #[test]
    fn a_check_without_the_memory_for_the_pictures_analyses_on_one_decoder_thread() {
        // A damaged picture makes a check on several decoder threads start again on one.
        const PICTURE_200: usize = 42_224;
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/prores-bursts-at-100.mov");
        let mut video = std::fs::read(&fixture).expect("read the video");
        video[PICTURE_200 + 4] = 0;
        let clip = scratch("prores_memory").join("damaged.mov");
        std::fs::write(&clip, video).expect("write the damaged video");
        let info = seizurecheck_decode::VideoFile::open(&clip)
            .expect("the damaged video opens")
            .info()
            .clone();

        let mut check = whole_file(Some("trace-2024"), 4);
        check.file = clip;
        let (width, height) = info.shown_size();
        let rate = super::frames_per_second(&info, 1);
        let analysis =
            super::memory::needed_at_most(&super::planned(&check, (width, height), rate));
        let pictures = super::memory::decoder_pictures("prores", width, height, 4);
        for (memory, starts_again) in [
            (analysis + pictures - 1, false),
            (analysis + pictures, true),
        ] {
            check.memory = Some(memory);
            let restarts = Restarts::default();
            assert!(super::measure(&check, &restarts, || None).is_err());
            assert_eq!(restarts.0.into_inner(), starts_again, "{memory}");
        }
    }

    #[test]
    fn the_pictures_of_the_decoder_threads_never_cost_the_parallel_pass() {
        let prores = fixture_info("prores-4444-alpha.mov");
        let run_on = |threads, offered, memory, parallel| {
            let mut check = whole_file(Some("ofcom-2017"), threads);
            check.memory = Some(memory);
            let threads = super::decoder_threads(&check, &prores, parallel, offered, None);
            let (analyzer, _, _) =
                super::analyzer_for_with(&check, prores.format, &prores, parallel, threads, None)
                    .expect("the analyzer starts");
            (threads, queue_of_bounds_pass(&analyzer))
        };
        let run = |memory, parallel| run_on(4, 2, memory, parallel);
        // The estimate for Ofcom is 160 MB and 50 + 455 + 5 bytes on each of 128 pixels. The
        // small parallel pass asks for 175 bytes per pixel more, the full one for twice the
        // estimate and 832 bytes per pixel for its queues. With two decoder threads each also asks
        // for the 4,096 bytes of their pictures.
        let small = 160_065_280 + 175 * 128;
        let full = 2 * 160_065_280 + 832 * 128;
        for (one_thread, below, from) in [(small, None, Some(4)), (full, Some(4), Some(16))] {
            assert_eq!(run(one_thread - 1, true), (2, below));
            assert_eq!(run(one_thread, true), (1, from));
            assert_eq!(run(one_thread + 4_095, true), (1, from));
            assert_eq!(run(one_thread + 4_096, true), (2, from));
            // A pass that is not parallel has nothing to lose.
            assert_eq!(run(one_thread, false), (2, None));
        }
        // With 3 replay workers (`8 + 4 + 4 = 16` pictures) and 6 still-seeking workers (`6 * 2 = 12`),
        // 5 decoder threads (what ADR 0603 gives on 24 threads) hold 16 pictures (`128` B/px),
        // while 24 decoder threads hold 24 pictures (`192` B/px, more than the 175 of the small pass).
        assert_eq!(super::pictures_in_decoding(24, 5), 16);
        let real_pictures = 128 * 128;
        let run_real = |memory, parallel| run_on(24, 5, memory, parallel);
        // What 5 threads would hold is enough for 8 more frames of 6 bytes per pixel in the queue of
        // the full pass.
        for (one_thread, below, from, with_spare) in [
            (small, None, Some(4), Some(4)),
            (full, Some(4), Some(16), Some(24)),
        ] {
            assert_eq!(run_real(one_thread - 1, true), (5, below));
            assert_eq!(run_real(one_thread, true), (1, from));
            assert_eq!(
                run_real(one_thread + real_pictures - 1, true),
                (1, with_spare)
            );
            assert_eq!(run_real(one_thread + real_pictures, true), (5, from));
            assert_eq!(run_real(one_thread, false), (5, None));
        }
        let pictures = 192 * 128;
        let run = |memory, parallel| run_on(24, 24, memory, parallel);
        assert_eq!(run(160_065_280 + pictures, true), (1, Some(4)));
        assert_eq!(run(small + pictures - 1, true), (1, Some(4)));
        assert_eq!(run(small + pictures, true), (24, Some(4)));
        assert_eq!(run(160_065_280 + pictures, false), (24, None));
    }

    /// How many frames can wait in a parallel pass, 4 in the small one and at least 16 in the full
    /// one, or `None` when every frame is measured in detail at once.
    fn queue_of_bounds_pass(analyzer: &super::ParallelAnalyzer) -> Option<usize> {
        analyzer
            .uses_bounds_pass()
            .then(|| analyzer.queue_capacity())
    }

    #[test]
    fn one_standard_uses_pattern_bounds_only_when_their_memory_fits() {
        use seizurecheck_core::colour::Transfer;
        use seizurecheck_decode::{Rational, VideoFile};

        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let mut info = VideoFile::open(path)
            .expect("the fixture opens")
            .info()
            .clone();
        // Just above 60 fps, the estimate must include the cost of the 61st frame.
        info.frame_rate = Some(Rational {
            numerator: 121,
            denominator: 2,
        });
        let format = info.format;
        // For 128 pixels at 61 fps, count 160 MB plus 50 shared bytes, 4 for the 61st frame, 5 for
        // the flash map and the rule's flashing allowance per pixel. The small parallel pass asks
        // for 175 bytes per pixel more, the full one for twice that estimate plus 832 bytes per
        // pixel for queued work.
        assert_eq!((format.width, format.height), (16, 8));
        let cases = [
            ("wcag-2-2-sc-2-3-1", 160_040_832, 320_188_160, false),
            ("trace-2024", 160_031_872, 320_170_240, false),
            ("iso-9241-391-2016", 160_079_872, 320_266_240, true),
            ("itu-r-bt1702-3", 160_065_152, 320_236_800, true),
            ("ofcom-2017", 160_065_792, 320_238_080, true),
            ("nhk-jba-2020", 160_070_272, 320_247_040, true),
        ];
        assert_eq!(cases.len(), crate::mapping::offered_rule_sets().len());
        for (id, estimate, reserve, eligible) in cases {
            let mut check = whole_file(Some(id), 4);
            let second = super::Seconds::new(1, std::num::NonZeroU64::MIN);
            let range = super::TimeRange::new(super::Seconds::ZERO, Some(second)).expect("a range");
            let queue = |check: &super::Check, format, parallel| {
                let (analyzer, _) =
                    super::analyzer_for(check, format, &info, parallel).expect("analyzer starts");
                queue_of_bounds_pass(&analyzer)
            };
            let uses_bounds =
                |check: &super::Check, format, parallel| queue(check, format, parallel).is_some();
            check.memory = Some(estimate);
            assert_eq!(super::memory_fit(&check, &info, 1), Fit::Enough, "{id}");
            let small = estimate + 175 * 128;
            for (memory, expected) in [
                (estimate, None),
                (small - 1, None),
                (small, Some(4)),
                (reserve - 1, Some(4)),
                (reserve, Some(16)),
            ] {
                check.memory = Some(memory);
                let expected = expected.filter(|_| eligible);
                assert_eq!(queue(&check, format, true), expected, "{id}, {memory}");
            }
            assert!(!uses_bounds(&check, format, false), "{id} retry");

            check.time_range = Some(range);
            assert!(!uses_bounds(&check, format, true), "{id} partial range");
            check.time_range = None;
            for threads in [1, 3] {
                check.threads = NonZeroUsize::new(threads).expect("positive thread count");
                assert!(
                    !uses_bounds(&check, format, true),
                    "{id}, threads={threads}"
                );
            }
            check.threads = NonZeroUsize::new(8).expect("positive thread count");
            let mut video = format;
            video.colour.transfer = Transfer::SdrVideo;
            assert_eq!(uses_bounds(&check, video, true), eligible, "{id} SDR");
            video.field_order = super::FieldOrder::TopFieldFirst;
            assert!(!uses_bounds(&check, video, true), "{id} interlaced");
            let mut hdr = format;
            hdr.colour.transfer = Transfer::Pq;
            assert!(!uses_bounds(&check, hdr, true), "{id} HDR");
        }
    }

    #[test]
    fn the_parallel_pass_of_a_stated_screen_waits_for_the_memory_of_its_other_fields() {
        use seizurecheck_core::viewing_condition::{Distance, Length, Screen, ViewingCondition};
        use seizurecheck_decode::{Rational, VideoFile};

        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let mut info = VideoFile::open(path)
            .expect("the fixture opens")
            .info()
            .clone();
        info.frame_rate = Some(Rational {
            numerator: 30,
            denominator: 1,
        });
        let format = info.format;
        assert_eq!((format.width, format.height), (16, 8));
        let seen_from = |distance: Distance| {
            ViewingCondition::stated(Screen::millimetres(509, 286), distance)
                .expect("a screen and a distance")
        };
        let far = Length::millimetres(711);
        let range = Distance::Range {
            nearest: Length::millimetres(500),
            farthest: far,
        };
        // 160 MB and 1,460 bytes for each of 128 pixels under all six rule sets with 20 for the
        // flash maps. The small parallel pass asks for 265 bytes per pixel more for two close frames
        // and 175 for its own frames, the full one for twice the estimate plus 2,688 bytes per pixel
        // for queued work. On a stated screen the estimate counts 260 bytes more for WCAG and twice
        // 190 for the Trace proposal, and for a range of distances 3 times 260 and 5 times 190.
        for (viewing_condition, small, full) in [
            (ViewingCondition::Default, 160_245_760, 320_722_944),
            (seen_from(far.into()), 160_327_680, 320_886_784),
            (seen_from(range), 160_467_200, 321_165_824),
        ] {
            let mut check = whole_file(None, 4);
            check.viewing_condition = viewing_condition;
            for (memory, queue) in [
                (small - 1, None),
                (small, Some(4)),
                (full - 1, Some(4)),
                (full, Some(16)),
            ] {
                check.memory = Some(memory);
                let (analyzer, _) =
                    super::analyzer_for(&check, format, &info, true).expect("analyzer starts");
                assert_eq!(
                    queue_of_bounds_pass(&analyzer),
                    queue,
                    "{viewing_condition:?} with {memory} bytes"
                );
            }
        }
    }

    /// A failure of one frame shows that frame once; a longer one shows its first frame, then
    /// its last.
    #[test]
    fn a_failure_shows_its_first_frame_and_its_last_when_that_is_another() {
        use seizurecheck_core::analysis::{Bounds, FrameTime};
        use seizurecheck_core::frame::{TimeBase, Timestamp};

        let at = |frame: u64| FrameTime {
            frame,
            timestamp: Timestamp {
                pts: i64::try_from(frame).expect("a small frame") * 40,
                time_base: TimeBase::new(1, 1000).expect("a time base"),
            },
        };
        let still = |first, last| crate::mapping::StillOf {
            frame: at(first),
            end: at(last),
            outline: Bounds {
                left: 0,
                top: 0,
                right: 16,
                bottom: 16,
            },
        };
        let frames = |first, last| {
            frames_shown(&still(first, last))
                .map(|shown| (shown.frame, shown.timestamp.pts))
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(7, 7), [(7, 280)]);
        assert_eq!(frames(7, 8), [(7, 280), (8, 320)]);
        assert_eq!(frames(7, 53), [(7, 280), (53, 2120)]);
    }

    /// An empty directory for one test. Unit tests get no `CARGO_TARGET_TMPDIR`, which the
    /// helper of the end-to-end tests uses, so this one is under the system's directory for
    /// temporary files.
    fn scratch(test: &str) -> PathBuf {
        let directory = std::env::temp_dir()
            .join("seizurecheck-cli-unit")
            .join(test);
        if directory.exists() {
            std::fs::remove_dir_all(&directory).expect("the old scratch directory is removed");
        }
        std::fs::create_dir_all(&directory).expect("the scratch directory is created");
        directory
    }

    /// The decoder's interpretations name the stream FFmpeg picks and a white backdrop, the
    /// defaults their decision records describe. Choosing others means rewording them in
    /// `decoder.rs` first.
    #[test]
    fn the_decoder_reads_the_stream_and_backdrop_the_interpretations_name() {
        let options = super::decoder_options();

        assert_eq!(options.stream, None);
        assert_eq!(options.backdrop, Backdrop::White);
    }

    #[test]
    fn the_available_memory_limits_a_run_without_a_stated_limit() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let options = super::CheckOptions {
            pictures: false,
            ..super::CheckOptions::default()
        };
        let refusal = super::measure(&super::Check::new(&path, &options), &super::Silent, || {
            Some(100 * crate::memory::MEGABYTE)
        })
        .err()
        .expect("even the fixed 160 MB exceeds the available 100 MB");

        assert!(
            refusal.to_string().contains("0.1 GB are available"),
            "{refusal}"
        );
    }

    /// The pictures of the report may take what is left of the allowance from before the file was
    /// read, which the file's own cached pages don't lower.
    #[test]
    fn the_allowance_is_the_least_of_the_stated_memory_and_the_first_reading() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let most_memory = |memory| {
            let options = super::CheckOptions {
                memory,
                ..super::CheckOptions::default()
            };
            let check = super::Check::new(&path, &options);
            let (checked, _) =
                super::measure(&check, &super::Silent, || Some(3 * GIGABYTE)).expect("a verdict");
            checked.most_memory
        };

        assert_eq!(most_memory(None), Some(3 * GIGABYTE));
        assert_eq!(most_memory(Some(2 * GIGABYTE)), Some(2 * GIGABYTE));
        assert_eq!(most_memory(Some(4 * GIGABYTE)), Some(3 * GIGABYTE));
    }

    #[test]
    fn the_frame_of_the_flash_maps_lies_in_the_checked_part_of_the_file() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let mut info = seizurecheck_decode::VideoFile::open(path)
            .expect("the fixture opens")
            .info()
            .clone();
        // Six minutes at 10 frames per second.
        info.animated_image = false;
        info.frame_count = Some(3_600);
        info.frame_rate = Some(seizurecheck_decode::Rational {
            numerator: 10,
            denominator: 1,
        });
        let seconds = |seconds| super::Seconds::new(seconds, core::num::NonZeroU64::MIN);
        for (range, position) in [
            (None, 1_800),
            (Some((300, Some(320))), 3_100),
            (Some((300, None)), 3_300),
            (Some((300, Some(5_940))), 3_300),
        ] {
            let time_range = range.map(|(from, to): (u64, Option<u64>)| {
                super::TimeRange::new(seconds(from), to.map(seconds)).expect("a range")
            });
            assert_eq!(
                super::map_frame_position(&info, time_range),
                position,
                "{range:?}"
            );
        }
    }

    #[test]
    fn the_frame_of_the_flash_maps_is_one_the_analysis_read() {
        use seizurecheck_core::analysis::Offered;
        use seizurecheck_core::frame::{Frame, Pixels, TimeBase, Timestamp};

        let (mut format, _) = fixture_1080p25_info();
        format.width = 2;
        format.height = 2;
        format.colour.matrix = seizurecheck_core::colour::Matrix::Identity;
        let at = |pts| Timestamp {
            pts,
            time_base: TimeBase::new(1, 25).expect("a time base"),
        };
        // The analysis reads the frames from `start` to 7 and ends at 8.
        for (start, wanted, kept) in [
            (4, 6, 6),
            (4, 2, 5),
            (4, 8, 5),
            (4, 20, 5),
            (0, 0, 0),
            (0, 1, 1),
            (0, 20, 0),
        ] {
            let frames = (0..10).map(|pts| {
                Ok(Frame::new(format, at(pts), Pixels::PackedRgb(vec![64; 12])).expect("a frame"))
            });
            let offers = super::offer(
                frames,
                &mut |frame, _| {
                    Ok(match frame.timestamp().pts {
                        8.. => Offered::Ended,
                        pts if pts < start => Offered::Skipped,
                        _ => Offered::Analysed,
                    })
                },
                Some(wanted),
                &mut super::Listener {
                    path: std::path::Path::new("video"),
                    progress: &super::Silent,
                    close_frames: None,
                },
            )
            .expect("frames to offer");
            let map_frame = offers.map_frame.expect("a frame for the maps");
            assert_eq!(
                map_frame.timestamp,
                at(kept),
                "frame {wanted} wanted from {start}"
            );
        }
    }

    /// The decoder can meet the picture before it gives the last ones of the range, and then the notes about
    /// the file would lack them.
    #[test]
    fn a_picture_too_large_right_after_the_range_ends_the_run_and_damage_there_does_not() {
        use seizurecheck_core::analysis::Offered;
        use seizurecheck_core::frame::{Frame, Pixels, TimeBase, Timestamp};
        use seizurecheck_decode::{DecodeError, PictureSize, Position, PresentationDecodeError};

        let (mut format, _) = fixture_1080p25_info();
        format.width = 2;
        format.height = 2;
        format.colour.matrix = seizurecheck_core::colour::Matrix::Identity;
        let refused_by = |error: &DecodeError, after: i64| {
            let time_base = TimeBase::new(1, 25).expect("a time base");
            let frames = (0..after)
                .map(|pts| {
                    let pixels = Pixels::PackedRgb(vec![64; 12]);
                    Ok(Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame"))
                })
                .chain([Err(PresentationDecodeError::Decode(error.clone()))]);
            let offers = super::offer(
                frames,
                &mut |frame, _| {
                    Ok(match frame.timestamp().pts {
                        3.. => Offered::Ended,
                        _ => Offered::Analysed,
                    })
                },
                None,
                &mut super::Listener {
                    path: std::path::Path::new("video"),
                    progress: &super::Silent,
                    close_frames: None,
                },
            )
            .expect("frames to offer");
            assert_eq!(offers.stopped, offers.refused.is_none());
            offers.refused.map(|error| error.to_string())
        };
        let too_large = DecodeError::TooManyPixels {
            size: PictureSize {
                width: 4096,
                height: 2176,
            },
        };
        assert_eq!(refused_by(&too_large, 4), Some(too_large.to_string()));
        // The frame at 4 came before it, so nothing is missing.
        assert_eq!(refused_by(&too_large, 5), None);
        let damaged = DecodeError::Damaged {
            position: Position {
                frame: 4,
                byte: None,
            },
            message: "words".to_owned(),
        };
        assert_eq!(refused_by(&damaged, 4), None);
    }

    /// Keeps the warnings it gets.
    #[derive(Default)]
    struct Warnings(std::sync::Mutex<Vec<String>>);

    impl super::Progress for Warnings {
        fn warn(&self, message: &str) {
            self.0.lock().expect("no panic").push(message.to_owned());
        }
    }

    #[test]
    fn two_close_frames_warn_once_and_only_among_the_frames_analysed() {
        use seizurecheck_core::analysis::Offered;
        use seizurecheck_core::frame::{Frame, Pixels, TimeBase, Timestamp};
        use seizurecheck_core::rule_set::Interval;

        let (mut format, _) = fixture_1080p25_info();
        format.width = 2;
        format.height = 2;
        format.colour.matrix = seizurecheck_core::colour::Matrix::Identity;
        // Times in milliseconds, of which the analysis reads those from 100 on.
        let warnings_of = |times: &[i64], told| {
            let frames = times.iter().map(|&pts| {
                let time_base = TimeBase::new(1, 1000).expect("a time base");
                let at = Timestamp { pts, time_base };
                Ok(Frame::new(format, at, Pixels::PackedRgb(vec![64; 12])).expect("a frame"))
            });
            let warnings = Warnings::default();
            let mut listener = super::Listener {
                path: std::path::Path::new("video"),
                progress: &warnings,
                close_frames: Some(super::CloseFrames {
                    shared_until: Interval::fraction(1, 65),
                    warning: "words".to_owned(),
                    told,
                    found: false,
                }),
            };
            super::offer(
                frames,
                &mut |frame, _| {
                    Ok(match frame.timestamp().pts {
                        ..100 => Offered::Skipped,
                        _ => Offered::Analysed,
                    })
                },
                None,
                &mut listener,
            )
            .expect("frames to offer");
            let found = listener.close_frames.expect("still looked for").found;
            (warnings.0.into_inner().expect("no panic"), found)
        };
        let words = vec!["video: words.".to_owned()];
        assert_eq!(warnings_of(&[100, 116, 132], false), (vec![], false));
        assert_eq!(warnings_of(&[100, 115, 132], false), (words.clone(), true));
        assert_eq!(warnings_of(&[100, 115, 130, 145], false), (words, true));
        // An attempt before this one gave the warning.
        assert_eq!(warnings_of(&[100, 115, 132], true), (vec![], true));
        // The frames before a time range are not analysed.
        assert_eq!(warnings_of(&[70, 80, 100, 120], false), (vec![], false));
    }

    #[test]
    fn a_memory_warning_comes_once_for_each_picture_size() {
        let printed = Warnings::default();
        let mut given = super::MemoryWarnings::default();
        for (size, words) in [
            ((640, 360), "small"),
            ((640, 360), "small again"),
            ((1280, 720), "large"),
        ] {
            given.give(size, std::path::Path::new("video"), words, &printed);
            assert!(given.has(size));
        }
        assert_eq!(
            printed.0.into_inner().expect("no panic"),
            ["video: small.", "video: large."]
        );
    }

    #[test]
    fn the_warning_of_close_frames_counts_the_pictures_of_the_decoder_threads() {
        let (format, info) = fixture_1080p25_info();
        let close = |beside, memory| {
            let mut check = whole_file(None, 1);
            check.memory = Some(memory);
            check.flash_maps = true;
            let (analyzer, _) =
                super::analyzer_for(&check, format, &info, false).expect("analyzer starts");
            super::CloseFrames::of(&check, &analyzer, &info, 1, beside, None)
        };
        let (width, height) = info.shown_size();
        let needed = 160_000_000 + 1_745 * u64::from(width) * u64::from(height);
        assert!(close(0, needed).is_none());
        assert!(close(0, needed - 1).is_some());
        assert!(close(1_000, needed + 1_000).is_none());
        let warned = close(1_000, needed + 999).expect("a byte short");
        assert!(!warned.told);
        // The fields come after the frames, and give the warning when those gave none.
        let after = |frames| {
            let close = close(0, needed - 1).expect("a byte short");
            close.after(&frames).told
        };
        assert!(!after(Fit::Enough));
        assert!(after(Fit::Perhaps("other figures".to_owned())));
    }

    #[test]
    fn a_rule_set_reads_the_count_of_another_one_only_where_both_count_alike() {
        let (format, info) = fixture_1080p25_info();
        let until = |ids: &[&str]| {
            let mut check = whole_file(None, 1);
            check
                .rule_sets
                .retain(|rule_set| ids.contains(&rule_set.id.as_str()));
            let (analyzer, _) =
                super::analyzer_for(&check, format, &info, false).expect("analyzer starts");
            analyzer.shares_a_count_until()
        };
        let all = [
            "wcag-2-2-sc-2-3-1",
            "trace-2024",
            "iso-9241-391-2016",
            "itu-r-bt1702-3",
            "ofcom-2017",
            "nhk-jba-2020",
        ];
        let iso = Some(seizurecheck_core::rule_set::Interval::fraction(1, 65));
        assert_eq!(until(&all), iso);
        assert_eq!(until(&["iso-9241-391-2016", "ofcom-2017"]), iso);
        assert_eq!(until(&["iso-9241-391-2016"]), None);
        // The Trace proposal counts on its own from the first frame, and on SDR video only Ofcom uses the
        // display that ISO 9241-391 uses.
        assert_eq!(
            until(&[
                "wcag-2-2-sc-2-3-1",
                "trace-2024",
                "itu-r-bt1702-3",
                "ofcom-2017",
                "nhk-jba-2020"
            ]),
            None
        );
        assert_eq!(
            until(&[
                "wcag-2-2-sc-2-3-1",
                "iso-9241-391-2016",
                "itu-r-bt1702-3",
                "nhk-jba-2020"
            ]),
            None
        );
    }

    #[test]
    fn a_field_measurement_needs_its_method_and_stopping_time() {
        let missing_state = super::field_state(None).expect_err("no field model");
        let missing_time = super::field_stop(
            crate::mapping::tests::clock(),
            None,
            "the field order changed".to_owned(),
        )
        .expect_err("no stopping time");
        assert_eq!(
            missing_state.to_string(),
            "the field check did not record how it reconstructed the pictures. There is no verdict, and no report was written."
        );
        assert_eq!(
            missing_time.to_string(),
            "the field check has no recorded end time. There is no verdict, and no report was written."
        );
    }

    #[test]
    fn the_frame_and_field_checks_need_the_same_number_of_rule_sets() {
        let (_, _, frames) = crate::mapping::tests::flash_entries();
        let error = super::both_ways(&frames, &[]).expect_err("missing field results");
        assert_eq!(
            error.to_string(),
            "the frame and field checks used different numbers of rule sets, 1 for frames and 0 for fields. There is no verdict, and no report was written."
        );
    }

    /// Two warnings print once only when the user would read the same words twice; a field
    /// warning with other figures prints, though the frames warned too.
    #[test]
    fn the_fields_warn_of_memory_unless_the_frames_gave_the_same_warning() {
        let warning = |figures: &str| Fit::Perhaps(format!("needs about {figures}"));
        let cases = [
            (warning("0.2 GB"), warning("0.2 GB"), None),
            (
                warning("0.2 GB"),
                warning("0.3 GB"),
                Some("needs about 0.3 GB"),
            ),
            (Fit::Enough, warning("0.3 GB"), Some("needs about 0.3 GB")),
            (warning("0.2 GB"), Fit::Enough, None),
            (Fit::Enough, Fit::Enough, None),
        ];
        for (frames, fields, printed) in cases {
            assert_eq!(
                field_memory_warning(&frames, &fields),
                printed,
                "{frames:?} {fields:?}"
            );
        }
    }

    #[test]
    fn a_file_that_is_still_being_copied_is_not_refused() {
        let path = scratch("a_file_that_is_still_being_copied").join("video");
        std::fs::write(&path, b"the first half").expect("written");
        let input = super::Input::read(&path, NonZeroUsize::MIN, None).expect("read");
        let refusal = || super::NoVerdict::refused(&path, "the file is damaged");
        let out_of_memory = super::NoVerdict::unfinished(&path, "not enough memory");

        assert_eq!(super::confirmed(refusal(), &path, &input).exit_code(), 2);

        std::fs::write(&path, b"the first half and the second").expect("written");
        let changed = super::confirmed(refusal(), &path, &input);
        assert_eq!(changed.exit_code(), 3);
        assert!(changed.to_string().contains("changed"), "{changed}");
        assert!(
            super::confirmed(out_of_memory, &path, &input)
                .to_string()
                .contains("not enough memory")
        );
    }

    #[test]
    fn replay_decode_threads_scales_for_solo_and_shared_workers() {
        assert_eq!(super::replay_decode_threads(1, 24), 8);
        assert_eq!(super::replay_decode_threads(0, 24), 8);
        assert_eq!(super::replay_decode_threads(2, 24), 4);
        assert_eq!(super::replay_decode_threads(3, 24), 4);
        assert_eq!(super::replay_decode_threads(4, 24), 4);
        assert_eq!(super::replay_decode_threads(1, 6), 6);
        assert_eq!(super::replay_decode_threads(2, 3), 3);
        // Single-threaded / `--jobs 1` cap stays strictly 1.
        assert_eq!(super::replay_decode_threads(1, 1), 1);
        assert_eq!(super::replay_decode_threads(4, 1), 1);
    }

    #[test]
    fn a_replay_worker_goes_back_to_the_first_picture_without_a_seek() {
        for (first, position, seeks) in [
            (0, 0, false),
            (0, 300, false),
            (1, 300, true),
            (299, 300, true),
            (300, 300, false),
            (549, 300, false),
            (550, 300, true),
        ] {
            assert_eq!(
                super::seeks_in_replay(first, position, 250),
                seeks,
                "from {position} to {first}"
            );
        }
    }

    #[test]
    fn should_reopen_replay_decoder_upgrades_on_seek_or_long_tail() {
        // Never reopen when desired_threads does not exceed cur_decode_threads.
        assert!(!super::should_reopen_replay_decoder(
            4, 4, true, true, true, 1000, 3000, 250
        ));
        assert!(!super::should_reopen_replay_decoder(
            8, 4, true, true, true, 1000, 3000, 250
        ));
        // Upgrade on seek when desired > cur.
        assert!(super::should_reopen_replay_decoder(
            4, 8, true, true, true, 1000, 1100, 250
        ));
        assert!(super::should_reopen_replay_decoder(
            4, 8, true, false, false, 100, 200, 250
        ));
        // Upgrade on long seekable stretch even when contiguous.
        assert!(super::should_reopen_replay_decoder(
            4, 8, false, true, true, 500, 1000, 250
        ));
        // Do not wastefully reopen for a short contiguous stretch or unseekable stream.
        assert!(!super::should_reopen_replay_decoder(
            4, 8, false, true, true, 500, 600, 250
        ));
        assert!(!super::should_reopen_replay_decoder(
            4, 8, false, false, true, 500, 1500, 250
        ));
        assert!(!super::should_reopen_replay_decoder(
            4, 8, false, true, false, 500, 1500, 250
        ));
    }

    #[test]
    fn the_pictures_know_when_they_have_every_still() {
        let directory = scratch("the_pictures_know_when_they_have_every_still");
        // Pictures::has_all_stills returns true for empty wanted, true once all wanted frames are
        // encoded with matching timestamps, and false on missing or mismatched frames.
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let video_path = directory.join("clip.apng");
        std::fs::copy(&fixture, &video_path).expect("fixture copied");
        let opts = seizurecheck_decode::Options {
            decode_threads: 1,
            ..seizurecheck_decode::Options::default()
        };
        let mut video = seizurecheck_decode::PresentedVideo::open_with(
            &video_path,
            &opts,
            seizurecheck_decode::Presentation::StoredPictures,
        )
        .expect("open apng");
        let first_frame = video.next().expect("has frame 0").expect("decoded frame 0");
        let second_frame = video.next().expect("has frame 1").expect("decoded frame 1");

        let mut pics = crate::stills::Pictures::new(16 << 20, WaitingPictures::default());
        assert!(pics.finish_and_check_all(&[]));
        let wanted_one = vec![crate::stills::Wanted {
            rule_set: "rule".to_owned(),
            failure: 0,
            frame: seizurecheck_core::analysis::FrameTime {
                frame: 0,
                timestamp: first_frame.timestamp(),
            },
            time: seizurecheck_report::Time::new(
                0,
                std::num::NonZeroU64::new(1).expect("non-zero"),
            ),
            outline: seizurecheck_core::analysis::Bounds {
                left: 0,
                top: 0,
                right: first_frame.format().width,
                bottom: first_frame.format().height,
            },
        }];
        assert!(
            !pics.finish_and_check_all(&wanted_one),
            "missing still must report finish_and_check_all == false"
        );
        // Capture into a fresh Pictures and call `finish_and_check_all` immediately (without
        // sleeping) so it joins in-flight background PNG workers first.
        let mut pics = crate::stills::Pictures::new(16 << 20, WaitingPictures::default());
        pics.capture_arc(0, std::sync::Arc::new(first_frame));
        assert!(
            pics.finish_and_check_all(&wanted_one),
            "cached still with matching timestamp must report finish_and_check_all == true"
        );
        let mut wanted_two = wanted_one.clone();
        wanted_two.push(crate::stills::Wanted {
            rule_set: "rule".to_owned(),
            failure: 1,
            frame: seizurecheck_core::analysis::FrameTime {
                frame: 1,
                timestamp: second_frame.timestamp(),
            },
            time: seizurecheck_report::Time::new(
                1,
                std::num::NonZeroU64::new(30).expect("non-zero"),
            ),
            outline: seizurecheck_core::analysis::Bounds {
                left: 0,
                top: 0,
                right: second_frame.format().width,
                bottom: second_frame.format().height,
            },
        });
        assert!(
            !pics.finish_and_check_all(&wanted_two),
            "missing frame 1 must report finish_and_check_all == false"
        );
        // Mismatched timestamp on cached frame 0 must also report false.
        let mut wanted_mismatch = wanted_one;
        wanted_mismatch[0].frame.timestamp = second_frame.timestamp();
        assert!(
            !pics.finish_and_check_all(&wanted_mismatch),
            "timestamp mismatch must report finish_and_check_all == false"
        );
    }

    /// Without room for the still frames the check still gives its report, without them.
    #[test]
    fn a_report_whose_pictures_were_given_up_has_no_still_frames() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/timecode-10h-flash.mov");
        let checked = super::check(&fixture, &super::CheckOptions::default()).expect("a verdict");
        let html = |checked: &super::Checked| {
            let mut html = Vec::new();
            checked.html().expect("a report")(&mut html).expect("it is written");
            String::from_utf8(html).expect("text")
        };
        assert_eq!(checked.exit_code(), crate::EXIT_FAIL);
        assert!(html(&checked).contains("First frame at"));

        assert!(!checked.lacks_pictures());

        checked.give_up_pictures();

        assert!(checked.lacks_pictures());
        assert!(!html(&checked).contains("First frame at"));
    }

    fn fixture_1080p25_info() -> (
        seizurecheck_core::frame::FrameFormat,
        seizurecheck_decode::VideoInfo,
    ) {
        use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use seizurecheck_core::frame::{BitDepth, FieldOrder, FrameFormat};
        use seizurecheck_decode::{Rational, VideoFile};

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let mut info = VideoFile::open(fixture)
            .expect("fixture opens")
            .info()
            .clone();
        let format = FrameFormat {
            width: 1920,
            height: 1080,
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        info.format = format;
        info.frame_rate = Some(Rational {
            numerator: 25,
            denominator: 1,
        });
        (format, info)
    }

    /// `tests/library.rs` and `tests/release_allocator.rs` choose the pass over their clip of 128 x 64
    /// pixels and 24 frames per second with these limits.
    #[test]
    fn the_memory_chooses_the_pass_over_a_small_clip() {
        let (mut format, mut info) = fixture_1080p25_info();
        (format.width, format.height) = (128, 64);
        info.format = format;
        info.frame_rate = Some(seizurecheck_decode::Rational {
            numerator: 24,
            denominator: 1,
        });
        let options = super::CheckOptions {
            threads: 8.try_into().expect("not 0"),
            ..Default::default()
        };
        let check = super::Check::new(std::path::Path::new("video"), &options);

        let pass = |bytes| super::pass_within(&check, &format, (128, 64), &info, 2, bytes);

        assert_eq!(pass(1_000_000_000), super::Pass::Parallel);
        assert_eq!(pass(250_000_000), super::Pass::SmallParallel);
        assert_eq!(pass(170_000_000), super::Pass::Single);
    }

    #[test]
    fn progress_counts_the_prefix_and_trailing_margin_but_stops_at_the_file_end() {
        let (_, mut info) = fixture_1080p25_info();
        info.animated_image = false;
        info.frame_count = Some(1_000);
        let seconds = |n| super::Seconds::new(n, std::num::NonZeroU64::MIN);
        let range = super::TimeRange::new(seconds(10), Some(seconds(12))).unwrap();
        let margins = super::Margins {
            from_start: true,
            before: seconds(0),
            after: seconds(1),
        };
        let limited = Some((range, margins));
        assert_eq!(super::expected_frames(&info, limited), Some(326));
        info.frame_count = Some(300);
        assert_eq!(super::expected_frames(&info, limited), Some(300));
        info.animated_image = true;
        assert_eq!(super::expected_frames(&info, limited), None);
    }

    #[test]
    fn a_check_without_an_html_report_keeps_no_pictures_while_it_reads() {
        let (format, info) = fixture_1080p25_info();
        let keeps_pictures = |html| {
            let mut check = whole_file(None, 24);
            check.pictures = html;
            let memory = Some(32_000_000_000);
            let (analyzer, mut pictures, _) =
                super::analyzer_for_with(&check, format, &info, true, 1, memory)
                    .expect("analyzer builds");
            assert!(analyzer.uses_bounds_pass());
            pictures.capture_handle().is_some()
        };

        assert!(keeps_pictures(true));
        assert!(!keeps_pictures(false));
    }

    #[derive(Debug)]
    struct ScheduleExpect {
        /// The one rule set or `None` for all, the threads, and the second the time range ends at or
        /// `None` for the whole file.
        asks: (Option<&'static str>, usize, Option<u64>),
        ram_gib: u64,
        bounds: bool,
        ahead: usize,
        qcap: usize,
        min_workers: usize,
        exact_workers: Option<usize>,
        budget: usize,
    }

    fn assert_cli_schedule(
        format: seizurecheck_core::frame::FrameFormat,
        info: &seizurecheck_decode::VideoInfo,
        expect: &ScheduleExpect,
    ) {
        let gib = 1024_u64 * 1024 * 1024;
        let (rule_set, threads, to) = expect.asks;
        let mut check = whole_file(rule_set, threads);
        check.time_range = to.map(|to| {
            let to = super::Seconds::new(to, std::num::NonZeroU64::MIN);
            super::TimeRange::new(super::Seconds::ZERO, Some(to)).expect("a range")
        });
        let (analyzer, _, frames_ahead) =
            super::analyzer_for_with(&check, format, info, true, 1, Some(expect.ram_gib * gib))
                .expect("analyzer builds");
        let label = format!("{expect:?}");
        assert_eq!(analyzer.uses_bounds_pass(), expect.bounds, "{label}");
        assert_eq!(frames_ahead, expect.ahead, "{label}");
        assert_eq!(analyzer.queue_capacity(), expect.qcap, "{label}");
        let small = expect.qcap == super::SMALL_PASS_FRAMES;
        assert_eq!(analyzer.batch_frames(), small.then_some(4), "{label}");
        assert_eq!(analyzer.pattern_queue() == 8, small, "{label}");
        // On 24 threads the replay has three workers, and two after the small pass. A plain pass
        // gets the number of the full one, but has no stretches to replay.
        if threads == 24 {
            let workers = if small { 2 } else { 3 };
            assert_eq!(
                super::replay_workers(&analyzer, 24),
                Some(workers),
                "{label}"
            );
        }
        assert!(analyzer.pattern_workers() >= expect.min_workers, "{label}");
        if let Some(exact) = expect.exact_workers {
            assert_eq!(analyzer.pattern_workers(), exact, "{label}");
        }
        assert_eq!(analyzer.recent_budget(), expect.budget, "{label}");
    }

    /// The small parallel pass, whatever the threads: under all six rule sets at 1080p25 it runs from
    /// 3.80 GiB, up to 15.66 GiB on 24 threads.
    #[test]
    fn with_less_memory_the_parallel_schedule_holds_few_frames() {
        let (format, info) = fixture_1080p25_info();
        let cases = [
            ScheduleExpect {
                asks: (None, 24, None),
                ram_gib: 15,
                bounds: true,
                ahead: 4,
                qcap: 4,
                min_workers: 2,
                exact_workers: Some(2),
                budget: 0,
            },
            ScheduleExpect {
                asks: (None, 24, None),
                ram_gib: 4,
                bounds: true,
                ahead: 4,
                qcap: 4,
                min_workers: 2,
                exact_workers: Some(2),
                budget: 0,
            },
            ScheduleExpect {
                asks: (None, 24, None),
                ram_gib: 3,
                bounds: false,
                ahead: 8,
                qcap: 16,
                min_workers: 0,
                exact_workers: Some(0),
                budget: 0,
            },
            // Fewer than 4 threads and rule sets without patterns gain nothing from it.
            ScheduleExpect {
                asks: (None, 3, None),
                ram_gib: 4,
                bounds: false,
                ahead: 8,
                qcap: 16,
                min_workers: 0,
                exact_workers: Some(0),
                budget: 0,
            },
            ScheduleExpect {
                asks: (Some("trace-2024"), 24, None),
                ram_gib: 1,
                bounds: false,
                ahead: 8,
                qcap: 16,
                min_workers: 0,
                exact_workers: Some(0),
                budget: 0,
            },
        ];
        for expect in &cases {
            assert_cli_schedule(format, &info, expect);
        }
    }

    /// Guards high-core CLI scheduling through the production memory-reserve and configuration
    /// path (`analyzer_for_with`) across 24, 12 and 4 threads: the queues of frames, bounded
    /// pattern-worker grants, in-memory replay windows, time-range fallback and concurrent replay
    /// worker counts for 1080p25 feature films.
    #[test]
    fn cli_parallel_schedule_allocates_workers_queues_and_replay_window_for_1080p() {
        let (format, info) = fixture_1080p25_info();
        let window = usize::try_from(1920_u64 * 1080 * 96).expect("window fits");
        let cases = [
            // 24t all-six: 32 GiB, and 16 GiB, a little more than the parallel pass with the
            // longer queue needs.
            ScheduleExpect {
                asks: (None, 24, None),
                ram_gib: 32,
                bounds: true,
                ahead: 8,
                qcap: 24,
                min_workers: 8,
                exact_workers: Some(8),
                budget: window,
            },
            ScheduleExpect {
                asks: (None, 24, None),
                ram_gib: 16,
                bounds: true,
                ahead: 8,
                qcap: 24,
                min_workers: 8,
                exact_workers: Some(8),
                budget: window,
            },
            // 24t and 12t Ofcom: the schedule raises the pattern workers from 2 to 8 and 6.
            ScheduleExpect {
                asks: (Some("ofcom-2017"), 24, None),
                ram_gib: 16,
                bounds: true,
                ahead: 8,
                qcap: 24,
                min_workers: 8,
                exact_workers: Some(8),
                budget: window,
            },
            ScheduleExpect {
                asks: (Some("ofcom-2017"), 12, None),
                ram_gib: 16,
                bounds: true,
                ahead: 8,
                qcap: 24,
                min_workers: 6,
                exact_workers: Some(6),
                budget: window,
            },
            // 12t all-six (8..15 range), 4t all-six (minimum parallel pass), and time-range fallback.
            ScheduleExpect {
                asks: (None, 12, None),
                ram_gib: 24,
                bounds: true,
                ahead: 8,
                qcap: 24,
                min_workers: 2,
                exact_workers: None,
                budget: window,
            },
            ScheduleExpect {
                asks: (None, 4, None),
                ram_gib: 32,
                bounds: true,
                ahead: 8,
                qcap: 24,
                min_workers: 2,
                exact_workers: Some(2),
                budget: 0,
            },
            ScheduleExpect {
                asks: (None, 24, Some(60)),
                ram_gib: 32,
                bounds: false,
                ahead: 8,
                qcap: 16,
                min_workers: 0,
                exact_workers: Some(0),
                budget: 0,
            },
        ];
        for expect in &cases {
            assert_cli_schedule(format, &info, expect);
        }
        for (threads, workers) in [
            (7, None),
            (8, Some(2)),
            (17, Some(2)),
            (18, Some(3)),
            (24, Some(3)),
            (64, Some(3)),
        ] {
            assert_eq!(
                super::replay_worker_count(threads, false),
                workers,
                "{threads} threads"
            );
            assert_eq!(
                super::replay_worker_count(threads, true),
                workers.map(|_| 2),
                "{threads} threads after the small pass"
            );
        }
    }
}
