//! One run of the command: read the arguments, check the file, write the reports and the
//! summary, and give the exit code.
//!
//! Every output is built in memory first. The reports are written only once the whole file was
//! analysed and every report was built, and a failure while writing removes what this run wrote,
//! so a run without a verdict leaves no report behind.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufWriter, IsTerminal as _, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use seizurecheck_core::analysis::{
    Analysis, AnalysisError, FrameTime, Offered, not_checked, unchecked_field_order,
};
use seizurecheck_core::colour::Transfer;
use seizurecheck_core::frame::{FieldOrder, Frame, PlanePool, Timestamp};
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};
use seizurecheck_decode::{
    Notes, Options, Presentation, PresentationDecodeError, PresentationState, PresentedVideo,
    VideoInfo,
};
use seizurecheck_report::{self as report, InputFile, Report, Sha3Digest, Verdict};
use sha3::{Digest as _, Sha3_256};
use tempfile::NamedTempFile;

use crate::arguments::{self, Check, Destination, Html, Request};
use crate::decoder;
use crate::displays;
use crate::mapping::{self, Clock, Entry};
use crate::marks;
use crate::memory;
use crate::no_verdict::{EXIT_FAIL, EXIT_PASS, EXIT_UNFINISHED, NoVerdict};
use crate::progress::Progress;
use crate::self_test;
use crate::stills::{self, Wanted};
use crate::summary;
use crate::terminal;
use crate::time_range;
use seizurecheck_core::analysis::ParallelAnalyzer;

/// Runs the command with the arguments that follow the program name and gives the exit code.
pub fn main(arguments: &[OsString]) -> u8 {
    match arguments::parse(arguments) {
        Request::Help => print(&arguments::help(&seizurecheck_decode::ffmpeg_version())),
        Request::Version => print(&format!(
            "{} {}\n",
            env!("CARGO_BIN_NAME"),
            env!("CARGO_PKG_VERSION")
        )),
        Request::SelfTest => self_test(),
        Request::Refused(message) => {
            let _ = io::stderr().write_all(message.as_bytes());
            EXIT_UNFINISHED
        }
        Request::Check(check) => match self::check(&check) {
            Ok(code) => code,
            Err(no_verdict) => {
                let _ = writeln!(io::stderr(), "{no_verdict}");
                no_verdict.exit_code()
            }
        },
    }
}

/// Runs the self-test, prints what it found and gives its exit code.
fn self_test() -> u8 {
    let outcome = Progress::during(|progress| {
        let outcome = self_test::run(progress);
        progress.clear();
        outcome
    });
    match outcome {
        Ok(outcome) => match print(&outcome.text) {
            EXIT_PASS => outcome.exit_code,
            unfinished => unfinished,
        },
        Err(reason) => {
            let _ = writeln!(
                io::stderr(),
                "seizurecheck: the self-test could not run: {}.",
                terminal::line(&reason)
            );
            EXIT_UNFINISHED
        }
    }
}

/// Writes `text` to `out`, standard output, all of it unless the reader stops early. A reader
/// that has gone, as `head` has once it printed its lines, took all it wanted, so that is no
/// failure. Windows reports it as the same kind of error. Why:
/// `docs/adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md`.
fn write_out(out: &mut impl io::Write, text: &str) -> io::Result<()> {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

/// Prints help, the version or the result of the self-test: exit code 0 once all of it is out or
/// its reader has gone, else 3.
fn print(text: &str) -> u8 {
    match write_out(&mut io::stdout().lock(), text) {
        Ok(()) => EXIT_PASS,
        Err(error) => {
            let _ = writeln!(
                io::stderr(),
                "seizurecheck: cannot write to standard output: {error}"
            );
            EXIT_UNFINISHED
        }
    }
}

/// Default lookahead capacity for the decoding thread when memory is constrained or single-threaded.
/// `docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md` records
/// the decoding thread.
const FRAMES_AHEAD_DEFAULT: usize = 8;

/// Larger lookahead capacity enabled only when multi-threaded analysis has verified memory headroom
/// for both the decoder queue and the analyzer worker queue.
const FRAMES_AHEAD_LARGE: usize = 128;

/// Analyzer worker queue capacity matching `FRAMES_AHEAD_LARGE` when budgeted.
const PARALLEL_QUEUE_DEFAULT: usize = 16;
const PARALLEL_QUEUE_LARGE: usize = 128;

/// Lookahead frame buffer for parallel replay stretch readers when 3+ readers run concurrently
/// (saves RAM & L3 while staying well ahead of the 12..16-frame multi-worker batch cap; 1..2 live
/// readers use 64 frames to stay ahead of the 24..48-frame batch cap).
const REPLAY_FRAMES_AHEAD: usize = 48;

/// How the decoder reads the file, the same in both passes.
fn decoder_options() -> Options {
    Options::default()
}

fn system_allowance(check: &Check, probe: fn() -> Option<u64>) -> Option<u64> {
    if check.memory.is_some() {
        None
    } else {
        probe()
    }
}

/// Checks the file and gives exit code 0 or 1, or why there is no verdict.
fn check(check: &Check) -> Result<u8, NoVerdict> {
    Progress::during(|progress| check_with_progress(check, progress, memory::available))
}

fn check_with_progress(
    check: &Check,
    progress: &Progress,
    probe: fn() -> Option<u64>,
) -> Result<u8, NoVerdict> {
    refuse_clashing_report_paths(check)?;
    refuse_unwritable_report_paths(check)?;
    // Hash the input synchronously before decoding begins (ADR 0107) and reuse across retries.
    progress.step("opening input", 0);
    // Linux charges cached input pages to the control group. Read the allowance
    // before the hash fills that cache and reuse it on retries.
    // docs/adr/0421-read-the-memory-allowance-before-hashing-the-video.md
    let available = system_allowance(check, probe);
    let input = input_file(&check.file)?;
    let whole_file = check.time_range.is_none() && check.positions.is_none();
    let decode_threads = if whole_file && check.threads.get() >= 4 {
        (check.threads.get() / 4).clamp(2, 5)
    } else {
        1
    };
    let mut warned_memory = false;
    check_using(
        check,
        &input,
        true,
        decode_threads,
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
fn confirmed(no_verdict: NoVerdict, path: &Path, input: &InputFile) -> NoVerdict {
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

fn replay_frames(stretches: &[(u64, u64)]) -> Option<u64> {
    stretches.iter().try_fold(0_u64, |sum, &(first, last)| {
        sum.checked_add(last.checked_sub(first)?)?.checked_add(1)
    })
}

/// Chooses how many FFmpeg decoder threads a parallel replay worker opens with:
/// `8` when running solo, `4` when sharing the machine with sibling replay workers,
/// always clamped to `max_replay_decode` (preserving single-threaded / `--threads 1` mode).
fn replay_decode_threads(active_readers: usize, max_replay_decode: usize) -> usize {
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

#[expect(
    clippy::too_many_lines,
    reason = "keeps decoding, range validation, analysis and report writing in execution order"
)]
fn check_using(
    check: &Check,
    input: &InputFile,
    parallel: bool,
    decode_threads: usize,
    warned_memory: &mut bool,
    available: Option<u64>,
    progress: &Progress,
) -> Result<u8, NoVerdict> {
    let path = &check.file;
    let mut options = decoder_options();
    options.decode_threads = decode_threads;
    let mut video = match PresentedVideo::open_with(path, &options, Presentation::StoredPictures) {
        Ok(video) => video,
        Err(_) if decode_threads > 1 => {
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                1,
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
    // A range given with a timecode or a frame number becomes a range in time once the file says
    // its frame rate and timecode.
    let resolved;
    let check = match check.positions {
        Some(positions) => {
            resolved = Check {
                time_range: Some(
                    positions
                        .resolve(&info)
                        .map_err(|reason| NoVerdict::unfinished(path, reason))?,
                ),
                ..check.clone()
            };
            &resolved
        }
        None => check,
    };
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
    let frames_fit = memory_fit_with(check, &info, 1, available);
    match &frames_fit {
        memory::Fit::Enough => {}
        memory::Fit::Perhaps(warning) => {
            if !*warned_memory {
                progress.clear();
                warn_of_memory(path, warning);
                *warned_memory = true;
            }
        }
        memory::Fit::Short(reason) => return Err(NoVerdict::unfinished(path, reason)),
    }
    let first = match video.next() {
        Some(Ok(frame)) => frame,
        Some(Err(_)) | None if decode_threads > 1 => {
            drop(video);
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                1,
                warned_memory,
                available,
                progress,
            );
        }
        None => return Err(NoVerdict::refused(path, "the file has no frames")),
        Some(Err(error)) => return Err(NoVerdict::decoding(path, &error)),
    };
    let (mut analyzer, mut pictures, frames_ahead) =
        analyzer_for_with(check, *first.format(), &info, parallel, available)
            .map_err(|error| NoVerdict::analysis(path, error))?;
    let limited = check
        .time_range
        .map(|range| {
            time_range::limit(&mut analyzer, range, &check.rule_sets)
                .map(|margins| (range, margins))
        })
        .transpose()
        .map_err(NoVerdict::run)?;
    let stage = if parallel {
        "analysing"
    } else {
        "full analysis"
    };
    progress.pass(stage, expected_frames(&info, limited), 65);
    let read = match decode(
        video,
        first,
        &mut analyzer,
        progress,
        path,
        &mut pictures,
        frames_ahead,
    ) {
        Ok(read) => read,
        Err(_) if decode_threads > 1 => {
            drop(analyzer);
            drop(pictures);
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                1,
                warned_memory,
                available,
                progress,
            );
        }
        Err(error) => return Err(error),
    };
    if !analyzer.resolved() {
        drop(analyzer);
        drop(pictures);
        progress.step("restarting full analysis", 0);
        return check_using(
            check,
            input,
            false,
            decode_threads,
            warned_memory,
            available,
            progress,
        );
    }
    if let Some(error) = read.refused {
        if decode_threads > 1 {
            drop(analyzer);
            drop(pictures);
            progress.step("retrying with one decoder thread", 0);
            return check_using(
                check,
                input,
                parallel,
                1,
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
    let (file_read, notes) = (read.decoded, read.notes);
    if let Some(reason) = check
        .positions
        .and_then(|_| time_range::Positions::rate_not_kept(&info, &notes))
    {
        return Err(NoVerdict::unfinished(path, reason));
    }
    let end = file_read.end;
    if let (Some((range, _)), Some(end)) = (limited, end)
        && let Some(reason) =
            time_range::starts_after_the_file(range, end, file_read.clock.pass.is_some())
    {
        return Err(NoVerdict::unfinished(path, reason));
    }
    progress.step("checking recent frames", 65);
    analyzer.replay_recent_arc(file_read.last_frame_ends, |position, frame| {
        pictures.capture_arc(position, frame);
    });
    analyzer.allow_retry();
    let replay_handled_parallel = if let Some(workers) = replay_worker_count(check.threads.get()) {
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
        }
        impl Drop for AsyncStretchReader {
            fn drop(&mut self) {
                self.live_readers.fetch_sub(1, Ordering::AcqRel);
                self.req_tx = None;
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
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
                    let needs_seek =
                        first < position || first.saturating_sub(position) >= SEEK_THRESHOLD;
                    if can_seek
                        && needs_seek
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
                // Parallel workers choose retries as they go. No final count exists yet.
                replay_started
                    .call_once(|| progress.pass("parallel replay including retries", None, 80));
                let Some(req_tx) = reader.req_tx.as_ref() else {
                    return;
                };
                let needed: Vec<bool> = (first..=last).map(need_frame).collect();
                let ahead = if reader.live_readers.load(Ordering::Acquire) <= 2 {
                    64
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
        let _ = analyzer.release_pass1_buffers_if_ready();
        if let Some(picture_capture) = pictures.capture_handle() {
            analyzer.replay_parallel_with_pictures(
                file_read.last_frame_ends,
                workers,
                make_reader,
                read_stretch,
                |pos, frame| picture_capture.capture_arc(pos, frame),
            )
        } else {
            analyzer.replay_parallel(
                file_read.last_frame_ends,
                workers,
                make_reader,
                read_stretch,
            )
        }
    } else {
        false
    };
    if !replay_handled_parallel {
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
    let Some(analysis) = file_read
        .finish(analyzer)
        .map_err(|error| NoVerdict::analysis(path, error))?
    else {
        drop(pictures);
        progress.step("restarting full analysis", 0);
        return check_using(
            check,
            input,
            false,
            decode_threads,
            warned_memory,
            available,
            progress,
        );
    };
    let decided = decoder::interpretations(&info, &notes, &options, file_read.clock);
    let range_end = check.time_range.and_then(TimeRange::to);
    let stated_entries = mapping::entries(&analysis, file_read.clock, &decided, range_end)
        .map_err(NoVerdict::run)?;
    // Why a file that states a display gamma is measured on a television too:
    // docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md, and
    // why a PNG that states a gamma is measured on the sRGB curve too:
    // docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md.
    let stated_transfer = analysis.format.colour.transfer;
    let other_displays = displays::other_displays(stated_transfer, info.png_gamma_tag);
    let one_display = other_displays.is_empty();
    let frame_entries = if other_displays.is_empty() {
        stated_entries
    } else {
        let others = other_displays
            .iter()
            .enumerate()
            .map(|(at, &display)| {
                measure_on_another_display(
                    check,
                    path,
                    &options,
                    &info,
                    progress,
                    available,
                    (&other_displays[..at], display),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        displays::combined(&stated_entries, &others).map_err(NoVerdict::run)?
    };
    // The automatic report comes with the summary, whose last line says where it is. A run whose
    // standard output is the JSON report writes no file it was not asked for.
    let automatic_enabled =
        check.html == Html::Automatic && check.json != Some(Destination::StandardOutput);
    let html_enabled = check.html.path().is_some() || automatic_enabled;
    let is_interlaced = decoder::has_interlaced_frames(&info, &notes);
    let mut pictures = Some(pictures);
    let mut preloaded_stills = None;
    // What the report says of the pixels over the limit, counted once the analysis has freed its
    // memory and before the file is checked for changes.
    let marks_source = marks::Source {
        path,
        options: &options,
        first: file_read.clock.first,
        threads: check.threads,
    };
    let mut marks = Vec::new();
    let mut early_unchanged: Option<PendingUnchanged> = None;

    // Why an interlaced file is measured twice:
    // docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md.
    let fields = if is_interlaced {
        measure_fields(
            check,
            path,
            &options,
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
        if html_enabled {
            let wanted =
                wanted_stills(&frame_entries, None, file_read.clock).map_err(NoVerdict::run)?;
            let mut pics = pictures.take().expect("pictures available once");
            let plan = marks::plan(&analysis, &frame_entries, one_display);
            let no_more_reads = pics.finish_and_check_all(&wanted) && !plan.reads_the_file();
            if no_more_reads {
                early_unchanged = Some(PendingUnchanged::start(path, input));
            }
            progress.step("reading still frames", 93);
            preloaded_stills = Some(stills::read_encoded_with_cache(
                path,
                &options,
                progress,
                None,
                &wanted,
                pics,
                check.threads,
            )?);
            marks = plan.carry_out(&marks_source, &analysis, progress);
            if !no_more_reads {
                early_unchanged = Some(PendingUnchanged::start(path, input));
            }
        } else {
            drop(pictures.take());
            early_unchanged = Some(PendingUnchanged::start(path, input));
        }
    }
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
    let video_in_words = video.in_brief_words(limited.is_some());
    let empty_frame_slots = video.empty_frame_slots;
    let unstated_length = video.unstated_length;
    let start_left_out = video.start_left_out.map(|start| start.in_words());
    let dropped_pictures = video
        .dropped_pictures
        .map(|dropped| dropped.in_words(limited.is_some()));
    let mut unchecked = match &fields {
        FieldMeasurement::Measured(fields) if fields.stopped.is_none() => {
            not_checked(false).into_iter().map(str::to_owned).collect()
        }
        _ => unchecked(&info, &notes),
    };
    if let FieldMeasurement::Measured(fields) = &fields
        && let Some(limit) = unchecked_field_order(fields.container_order, fields.state.field_order)
    {
        unchecked.push(limit.to_owned());
    }
    let inconsistent = |error| NoVerdict::run(format!("the report is inconsistent: {error}"));
    let results = entries.iter().map(|entry| entry.result.clone()).collect();
    let tool_version = env!("CARGO_PKG_VERSION");
    let mut report = match &fields {
        FieldMeasurement::Measured(fields) => Report::measured_both_ways(
            tool_version,
            input.clone(),
            video,
            viewing_condition.clone(),
            unchecked.clone(),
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
            input.clone(),
            video,
            viewing_condition.clone(),
            unchecked.clone(),
            results,
        ),
    }
    .map_err(inconsistent)?;
    if let FieldMeasurement::NotMeasured(reason) = &fields {
        report = report
            .with_fields_not_measured(reason.clone())
            .map_err(inconsistent)?;
    }
    let from_counts_frames = check
        .positions
        .is_some_and(time_range::Positions::starts_at_a_frame);
    let stated =
        limited.map(|(range, margins)| file_read.stated(range, margins, from_counts_frames));
    if let Some(stated) = stated {
        report = report.of_time_range(stated).map_err(inconsistent)?;
    }

    let mut outputs: Vec<(PathBuf, OutputContent)> = Vec::new();
    let mut json_to_standard_output = None;
    let mut automatic_html = None;
    let mut verified_unchanged = false;
    if html_enabled {
        let mut stills = if let Some(stills) = preloaded_stills {
            stills
        } else {
            progress.step("reading still frames", 93);
            let wanted =
                wanted_stills(&frame_entries, None, file_read.clock).map_err(NoVerdict::run)?;
            stills::read_encoded_with_cache(
                path,
                &options,
                progress,
                None,
                &wanted,
                pictures.take().expect("pictures available once"),
                check.threads,
            )?
        };
        if let FieldMeasurement::Measured(fields) = &fields {
            let wanted = wanted_stills(&fields.entries, Some(&frame_entries), fields.decoded.clock)
                .map_err(NoVerdict::run)?;
            progress.step("reading field stills", 94);
            stills.extend(stills::read_encoded(
                path,
                &options,
                progress,
                Some(fields.state),
                &wanted,
                check.threads,
            )?);
        }
        if is_interlaced {
            marks = marks::plan(&analysis, &frame_entries, one_display).carry_out(
                &marks_source,
                &analysis,
                progress,
            );
        }
        if let FieldMeasurement::Measured(fields) = &fields {
            marks.extend(marks::of_fields(&fields.entries, &frame_entries));
        }
        progress.step("rendering and writing reports", 96);
        // All reads of the input file are complete; run (1) unchanged-file verification
        // (reusing the early verifier when already started), (2) JSON serialisation + side-file
        // write, and (3) HTML view construction + streaming concurrently across three threads.
        let html_path = check.html.path();
        let auto_name = automatic_enabled.then(|| automatic_name(path));
        let json_dest = &check.json;
        let pending_verify = early_unchanged.take();
        let (unchanged_result, json_result, html_result) = thread::scope(|scope| {
            let verify = pending_verify
                .is_none()
                .then(|| scope.spawn(|| unchanged(path, input)));
            let json_job = json_dest.as_ref().map(|dest| {
                let report_ref = &report;
                scope.spawn(move || match dest {
                    Destination::StandardOutput => JsonPrepared::Stdout(report_ref.to_json()),
                    Destination::File(json) => {
                        let text = report_ref.to_json();
                        let prepared = written_beside(json, &text);
                        JsonPrepared::File(json.clone(), prepared)
                    }
                })
            });
            let built = report.html_writer_with_validated_stills(
                stills.iter().map(|still| {
                    (
                        still.rule_set.as_str(),
                        still.failure,
                        still.time,
                        still.width,
                        still.height,
                        still.outline,
                        still.data_uri.clone(),
                    )
                }),
                &marks,
            );
            drop(stills);
            let html_work = built.map(|writer| {
                if let Some(html) = html_path {
                    let prepared = written_beside_stream(html, &*writer);
                    drop(writer);
                    (Some(prepared), None, None)
                } else if let Some(ref name) = auto_name {
                    let clashes_json =
                        matches!(json_dest, Some(Destination::File(j)) if same_file(name, j));
                    let prepared = if same_file(name, path) || clashes_json {
                        None
                    } else {
                        Some(side_file_stream(name, false, &*writer))
                    };
                    let keep_writer = if matches!(prepared, Some(Ok(_))) {
                        drop(writer);
                        None
                    } else {
                        Some(writer)
                    };
                    (None, prepared, keep_writer)
                } else {
                    drop(writer);
                    (None, None, None)
                }
            });
            let unchanged_result = match (pending_verify, verify) {
                (Some(pending), _) => pending.finish(),
                (None, Some(handle)) => handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                (None, None) => unreachable!("verify spawned whenever pending_verify is None"),
            };
            let json_out = json_job.map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            });
            (unchanged_result, json_out, html_work)
        });
        unchanged_result?;
        verified_unchanged = true;
        if let Some(json_out) = json_result {
            match json_out {
                JsonPrepared::File(json, prepared) => {
                    outputs.push((json, OutputContent::Prepared(prepared)));
                }
                JsonPrepared::Stdout(json_text) => json_to_standard_output = Some(json_text),
            }
        }
        let (prepared_explicit, prepared_auto, writer) = html_result
            .map_err(|error| NoVerdict::run(format!("the HTML report can't be built: {error}")))?;
        if let Some(html) = html_path {
            outputs.push((
                html.clone(),
                OutputContent::Prepared(prepared_explicit.expect("explicit HTML prepared")),
            ));
        } else if let Some(name) = auto_name {
            automatic_html = Some(Automatic {
                name,
                writer,
                prepared_primary: prepared_auto,
                input: path,
            });
        }
    } else {
        drop(pictures.take());
        progress.step("preparing output and verifying input", 96);
        match &check.json {
            Some(Destination::StandardOutput) => {
                let pending_verify = early_unchanged.take();
                let (json, unchanged_result) = thread::scope(|scope| {
                    let verify = pending_verify
                        .is_none()
                        .then(|| scope.spawn(|| unchanged(path, input)));
                    let json = report.to_json();
                    let unchanged_result = match (pending_verify, verify) {
                        (Some(pending), _) => pending.finish(),
                        (None, Some(handle)) => handle
                            .join()
                            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                        (None, None) => {
                            unreachable!("verify spawned whenever pending_verify is None")
                        }
                    };
                    (json, unchanged_result)
                });
                unchanged_result?;
                verified_unchanged = true;
                json_to_standard_output = Some(json);
            }
            Some(Destination::File(json_path)) => {
                let pending_verify = early_unchanged.take();
                let (prepared_json, unchanged_result) = thread::scope(|scope| {
                    let verify = pending_verify
                        .is_none()
                        .then(|| scope.spawn(|| unchanged(path, input)));
                    let json = report.to_json();
                    let prepared = written_beside(json_path, &json);
                    let unchanged_result = match (pending_verify, verify) {
                        (Some(pending), _) => pending.finish(),
                        (None, Some(handle)) => handle
                            .join()
                            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                        (None, None) => {
                            unreachable!("verify spawned whenever pending_verify is None")
                        }
                    };
                    (prepared, unchanged_result)
                });
                unchanged_result?;
                verified_unchanged = true;
                outputs.push((json_path.clone(), OutputContent::Prepared(prepared_json)));
            }
            None => {}
        }
    }
    if let Some(pending) = early_unchanged.take() {
        pending.finish()?;
        verified_unchanged = true;
    }
    if !verified_unchanged {
        unchanged(path, input)?;
    }
    if !outputs.is_empty() || automatic_html.is_some() {
        progress.step("placing reports", 98);
    }
    let exit_code = if entries
        .iter()
        .any(|entry| entry.result.verdict == Verdict::Fail)
    {
        EXIT_FAIL
    } else {
        EXIT_PASS
    };
    write_everything(
        outputs,
        automatic_html,
        |automatic| {
            if io::stdout().is_terminal() {
                progress.clear();
            } else {
                progress.step("writing standard output", 99);
            }
            match json_to_standard_output {
                Some(json) => json,
                None => summary::text(
                    &entries,
                    &summary::Context {
                        exit_code,
                        video: &video_in_words,
                        viewing_condition: &viewing_condition,
                        notices: notices(&info, empty_frame_slots, unstated_length)
                            .into_iter()
                            .chain(displays::notice(
                                stated_transfer,
                                info.png_gamma_tag,
                                &check.rule_sets,
                            ))
                            .chain(fields.notices())
                            .collect(),
                        not_checked: &unchecked,
                        time_range: stated,
                        start_left_out: start_left_out.as_deref(),
                        dropped_pictures: dropped_pictures.as_deref(),
                        full_report: match (&check.html, automatic) {
                            (Html::At(html), _) => {
                                summary::FullReport::At(html.display().to_string())
                            }
                            (Html::Automatic, Some(Ok(placed))) => {
                                summary::FullReport::At(placed.display().to_string())
                            }
                            (Html::Automatic, Some(Err(reason))) => {
                                summary::FullReport::NotWritten(reason)
                            }
                            // A summary always has an automatic report to name unless --no-html is given.
                            (Html::Off, _) | (Html::Automatic, None) => summary::FullReport::Off,
                        },
                    },
                ),
            }
        },
        check.colour,
    )?;
    progress.step("complete", 100);
    Ok(exit_code)
}

/// The name of the automatic HTML report of `file`: its own name with `.seizurecheck.html` added,
/// so the reports of several videos in one directory do not replace each other.
fn automatic_name(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or(file.as_os_str()).to_os_string();
    name.push(".seizurecheck.html");
    PathBuf::from(name)
}

/// What a report file holds before it is persisted into place.
enum OutputContent {
    #[cfg(all(test, unix))]
    Text(String),
    Prepared(Result<NamedTempFile, NoVerdict>),
}

/// Result of concurrent JSON serialisation (and optional side-file write) during finalize.
enum JsonPrepared {
    Stdout(String),
    File(PathBuf, Result<NamedTempFile, NoVerdict>),
}

type HtmlWriter = Box<dyn Fn(&mut dyn io::Write) -> io::Result<()> + Send + Sync>;

/// The HTML report a run writes without being asked.
struct Automatic<'a> {
    /// The report's file name, placed in the working directory or the one for temporary files.
    name: PathBuf,
    /// Streams the rendered HTML document directly into any writer (`None` once `prepared_primary`
    /// already streamed it into a `NamedTempFile` and the writer was dropped early).
    writer: Option<HtmlWriter>,
    /// Pre-streamed side file for the working directory candidate, if prepared concurrently.
    prepared_primary: Option<io::Result<NamedTempFile>>,
    /// The file checked, which the report must never replace.
    input: &'a Path,
}

/// What seizurecheck does not check yet in this file.
fn unchecked(info: &VideoInfo, notes: &Notes) -> Vec<String> {
    not_checked(decoder::has_interlaced_frames(info, notes))
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// Whether an analysis of pictures of the file at `rate_factor` times its frame rate fits in the
/// memory it may take. Without this, a picture too large for the machine ends the run with the
/// system's kill or an aborted allocation, and no message that says why.
#[cfg(test)]
fn analyzer_for(
    check: &Check,
    format: seizurecheck_core::frame::FrameFormat,
    info: &VideoInfo,
    parallel: bool,
) -> Result<(ParallelAnalyzer, stills::Pictures), AnalysisError> {
    let available = system_allowance(check, memory::available);
    analyzer_for_with(check, format, info, parallel, available)
        .map(|(analyzer, pictures, _)| (analyzer, pictures))
}

fn analyzer_for_with(
    check: &Check,
    format: seizurecheck_core::frame::FrameFormat,
    info: &VideoInfo,
    parallel: bool,
    available_memory: Option<u64>,
) -> Result<(ParallelAnalyzer, stills::Pictures, usize), AnalysisError> {
    let bytes = check.memory.or(available_memory).unwrap_or(0);
    let fps = info
        .frame_rate
        .map(|rate| u64::from(rate.numerator).div_ceil(u64::from(rate.denominator)));
    let estimate = memory::needed_at_most(format.width, format.height, fps, &check.rule_sets);
    let pixels = u64::from(format.width) * u64::from(format.height);
    let queues = parallel_buffer_bytes(pixels, check.rule_sets.len(), check.threads.get());
    let reserve = estimate.saturating_mul(2).saturating_add(queues);
    let parallel = parallel
        && check.time_range.is_none()
        && bytes >= reserve
        && format.field_order == seizurecheck_core::frame::FieldOrder::Progressive
        && matches!(
            format.colour.transfer,
            seizurecheck_core::colour::Transfer::SdrVideo
                | seizurecheck_core::colour::Transfer::Srgb
        );
    let capture = check.html.path().is_some()
        || (check.html == Html::Automatic && check.json != Some(Destination::StandardOutput));
    let has_patterns = check.rule_sets.iter().any(|rule| rule.pattern.is_some());
    let schedule = plan_parallel_schedule(
        parallel,
        capture,
        has_patterns,
        check.rule_sets.len(),
        check.threads.get(),
        pixels,
        bytes,
        reserve,
    );
    ParallelAnalyzer::new(
        &check.rule_sets,
        check.viewing_condition,
        format,
        check.threads,
        parallel,
        schedule.image_bytes,
    )
    .map(|mut analyzer| {
        if schedule.queue_capacity != PARALLEL_QUEUE_DEFAULT {
            analyzer.set_queue_capacity(schedule.queue_capacity);
        }
        if parallel
            && has_patterns
            && schedule.granted_pattern_workers > schedule.default_pattern_workers
        {
            analyzer.set_pattern_workers(schedule.granted_pattern_workers);
        }
        if let Some(budget) = schedule.recent_budget
            && budget > 0
        {
            analyzer.keep_recent(budget);
        }
        (
            analyzer,
            stills::Pictures::new(schedule.image_bytes),
            schedule.frames_ahead,
        )
    })
}

/// Number of concurrent post-Pass-1 replay workers, or `None` when sequential replay is used.
fn replay_worker_count(threads: usize) -> Option<usize> {
    (threads >= 8).then(|| (threads / 6).clamp(2, 4))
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
    // Budget extra lookahead queue frames explicitly before enabling large queues so high-depth
    // 4K or memory-constrained runs stay within the memory estimate.
    let extra_queue_frames = u64::try_from(
        (FRAMES_AHEAD_LARGE - FRAMES_AHEAD_DEFAULT)
            + (PARALLEL_QUEUE_LARGE - PARALLEL_QUEUE_DEFAULT),
    )
    .expect("queue frame delta fits u64");
    let extra_queue_bytes = pixels.saturating_mul(6).saturating_mul(extra_queue_frames);
    let (frames_ahead, queue_capacity) = if parallel && threads >= 4 && spare >= extra_queue_bytes {
        spare = spare.saturating_sub(extra_queue_bytes);
        (FRAMES_AHEAD_LARGE, PARALLEL_QUEUE_LARGE)
    } else {
        (FRAMES_AHEAD_DEFAULT, PARALLEL_QUEUE_DEFAULT)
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
    let recent_budget = if parallel && has_patterns && rule_sets_len >= 6 && threads >= 12 {
        usize::try_from(pixels.saturating_mul(6 * 256)).ok()
    } else if parallel && has_patterns && threads >= 8 && spare > 0 {
        let half_spare = (spare / 2).min(pixels.saturating_mul(6 * 256));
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
        frames_ahead,
        queue_capacity,
        default_pattern_workers,
        granted_pattern_workers,
        recent_budget,
        image_bytes,
    }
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
    let available = system_allowance(check, memory::available);
    memory_fit_with(check, info, rate_factor, available)
}

fn memory_fit_with(
    check: &Check,
    info: &VideoInfo,
    rate_factor: u64,
    available_memory: Option<u64>,
) -> memory::Fit {
    let Some(allowed) = check
        .memory
        .map(memory::Allowed::Stated)
        .or_else(|| available_memory.map(memory::Allowed::Available))
    else {
        return memory::Fit::Enough;
    };
    // The frames the analysis holds are those as shown, stretched to square pixels.
    let (width, height) = info.shown_size();
    memory::fit(
        width,
        height,
        info.frame_rate.map(|rate| {
            (u64::from(rate.numerator) * rate_factor).div_ceil(u64::from(rate.denominator))
        }),
        &check.rule_sets,
        allowed,
    )
}

/// Writes the warning that an analysis may not fit in memory to standard error: the analysis
/// starts, and the user learns before it starts that the system may end it.
fn warn_of_memory(path: &Path, warning: &str) {
    let line = format!("seizurecheck: warning: {}: {warning}.", path.display());
    let _ = writeln!(io::stderr(), "{}", terminal::line(&line));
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
    entries: Vec<Entry>,
    decoded: Decoded,
    notes: Notes,
    state: PresentationState,
    /// Where and why the model stopped before the end, when it did.
    stopped: Option<report::FieldsStopped>,
}

impl FieldMeasurement {
    /// What the summary says about the fields.
    fn notices(&self) -> Vec<String> {
        match self {
            Self::NotInterlaced => Vec::new(),
            Self::NotMeasured(reason) => vec![format!("The fields were not measured: {reason}.")],
            Self::Measured(fields) => std::iter::once(format!(
                "Measured on the frames as decoded and on the fields, each on its own; a rule set \
                 fails when either fails. {}",
                crate::presentation::ASSUMPTION
            ))
            .chain(fields.stopped.as_ref().map(|stopped| {
                format!(
                    "The fields were measured up to {} only, where the model stopped: {}.",
                    stopped.at.in_words(),
                    stopped.reason
                )
            }))
            .collect(),
        }
    }
}

/// Measures the frames of `path` again with the transfer function `display`, under the rule sets
/// of `check` whose model of it differs from their model of the file's own transfer function and
/// of each display measured before it, `earlier`, over the time range of `check`. The entries hold those rule sets alone.
/// The first pass decoded these frames, so an error here is not the file's fault.
fn measure_on_another_display(
    check: &Check,
    path: &Path,
    options: &Options,
    info: &VideoInfo,
    progress: &Progress,
    available_memory: Option<u64>,
    (earlier, display): (&[Transfer], Transfer),
) -> Result<Vec<Entry>, NoVerdict> {
    let rule_sets = displays::measured_again(
        &check.rule_sets,
        info.format.colour.transfer,
        earlier,
        display,
    );
    if rule_sets.is_empty() {
        return Ok(Vec::new());
    }
    let again = Check {
        rule_sets,
        ..check.clone()
    };
    let options = Options {
        transfer: Some(display),
        ..options.clone()
    };
    let mut video = PresentedVideo::open_with(path, &options, Presentation::StoredPictures)
        .map_err(|error| NoVerdict::unfinished(path, error))?;
    let first = match video.next() {
        Some(Ok(frame)) => frame,
        Some(Err(error)) => return Err(NoVerdict::unfinished(path, error)),
        None => return Err(NoVerdict::unfinished(path, "the file has no frames")),
    };
    let (mut analyzer, mut pictures, frames_ahead) =
        analyzer_for_with(&again, *first.format(), info, false, available_memory)
            .map_err(|error| NoVerdict::analysis(path, error))?;
    let limited = again
        .time_range
        .map(|range| {
            time_range::limit(&mut analyzer, range, &again.rule_sets)
                .map(|margins| (range, margins))
        })
        .transpose()
        .map_err(NoVerdict::run)?;
    progress.pass(
        displays::pass_label(display),
        expected_frames(info, limited),
        90,
    );
    let read = decode(
        video,
        first,
        &mut analyzer,
        progress,
        path,
        &mut pictures,
        frames_ahead,
    )?;
    if let Some(error) = read.refused {
        return Err(NoVerdict::unfinished(path, error));
    }
    let analysis = read
        .decoded
        .finish(analyzer)
        .map_err(|error| NoVerdict::analysis(path, error))?
        .expect("an analysis on one thread measures patterns in full detail");
    let decided = decoder::interpretations(info, &read.notes, &options, read.decoded.clock);
    mapping::entries(
        &analysis,
        read.decoded.clock,
        &decided,
        again.time_range.and_then(TimeRange::to),
    )
    .map_err(NoVerdict::run)
}

/// Measures the fields of the interlaced file `path`, each shown on its own as the
/// spatial-bob-repeat model reconstructs it, over the time range of `check`. A file the model
/// does not admit from its first pictures on is not measured, and the result says why. Where the
/// model stops later, the fields before that point keep what they found.
fn measure_fields(
    check: &Check,
    path: &Path,
    options: &Options,
    info: &VideoInfo,
    progress: &Progress,
    frames_fit: &memory::Fit,
    available_memory: Option<u64>,
) -> Result<FieldMeasurement, NoVerdict> {
    let mut measurement = measure_fields_on_display(
        check,
        path,
        options,
        info,
        progress,
        Some(frames_fit),
        available_memory,
    )?;
    let FieldMeasurement::Measured(fields) = &mut measurement else {
        return Ok(measurement);
    };
    let stated = info.format.colour.transfer;
    let displays = displays::other_displays(stated, info.png_gamma_tag);
    let mut others = Vec::new();
    for (at, &display) in displays.iter().enumerate() {
        let rule_sets =
            displays::measured_again(&check.rule_sets, stated, &displays[..at], display);
        if rule_sets.is_empty() {
            continue;
        }
        let again = Check {
            rule_sets,
            ..check.clone()
        };
        let override_display = Options {
            transfer: Some(display),
            ..options.clone()
        };
        let second = measure_fields_on_display(
            &again,
            path,
            &override_display,
            info,
            progress,
            None,
            available_memory,
        )?;
        // One presentation record maps every display's failures back to source fields.
        let FieldMeasurement::Measured(other) = second else {
            return Err(NoVerdict::run(
                "the second display could not measure the same fields",
            ));
        };
        if fields.state.samples != other.state.samples
            || fields.state.source_pictures != other.state.source_pictures
            || fields.state.field_order != other.state.field_order
            || fields.state.interval_origin != other.state.interval_origin
            || fields.stopped != other.stopped
        {
            return Err(NoVerdict::run("the displays measured different fields"));
        }
        others.push(other.entries);
    }
    if !others.is_empty() {
        fields.entries = displays::combined(&fields.entries, &others).map_err(NoVerdict::run)?;
    }
    Ok(measurement)
}

/// The first display checks the full set of rules and reports any extra memory the fields need.
/// Each later display runs separately with only the rules whose photometric model changes.
fn measure_fields_on_display(
    check: &Check,
    path: &Path,
    options: &Options,
    info: &VideoInfo,
    progress: &Progress,
    frames_fit: Option<&memory::Fit>,
    available_memory: Option<u64>,
) -> Result<FieldMeasurement, NoVerdict> {
    let mut video = PresentedVideo::open_with(path, options, Presentation::SpatialBobRepeat)
        .map_err(|error| NoVerdict::decoding(path, &PresentationDecodeError::Decode(error)))?;
    let first = match video.next() {
        Some(Ok(first)) => first,
        Some(Err(error)) if !model_refusal(&error) => {
            return Err(NoVerdict::decoding(path, &error));
        }
        Some(Err(error)) => return Ok(FieldMeasurement::NotMeasured(refusal_words(&error))),
        None => {
            return Ok(FieldMeasurement::NotMeasured(
                "the field model found no picture".to_owned(),
            ));
        }
    };
    // A model that splits no picture into fields measures the frames again and checks no field.
    if video
        .state()
        .is_none_or(|state| state.field_order == FieldOrder::Progressive)
    {
        return Ok(FieldMeasurement::NotMeasured(
            "the first picture is progressive, and the field model measures the fields from the \
             first picture on"
                .to_owned(),
        ));
    }
    let fields_fit = memory_fit_with(check, info, 2, available_memory);
    if let memory::Fit::Short(short) = fields_fit {
        return Ok(FieldMeasurement::NotMeasured(short));
    }
    if let Some(warning) = frames_fit.and_then(|fit| field_memory_warning(fit, &fields_fit)) {
        progress.clear();
        warn_of_memory(path, warning);
    }
    let (mut analyzer, mut pictures, frames_ahead) =
        analyzer_for_with(check, *first.format(), info, false, available_memory)
            .map_err(|error| NoVerdict::analysis(path, error))?;
    let limited = check
        .time_range
        .map(|range| {
            time_range::limit(&mut analyzer, range, &check.rule_sets)
                .map(|margins| (range, margins))
        })
        .transpose()
        .map_err(NoVerdict::run)?;
    let fields = expected_frames(info, limited).and_then(|n| n.checked_mul(2));
    progress.pass("analysing fields", fields, 93);
    let container_order = video.container_field_order();
    let read = decode(
        video,
        first,
        &mut analyzer,
        progress,
        path,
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
    let analysis = match (finished, &stopped) {
        (Ok(analysis), _) => analysis,
        // The frames of the range give the verdict; the fields of it were never read.
        (Err(AnalysisError::NoFrameInTheTimeRange), Some(stopped)) => {
            return Ok(FieldMeasurement::NotMeasured(format!(
                "the model stopped at {}, before the time range: {}",
                stopped.at.in_words(),
                stopped.reason
            )));
        }
        (Err(error), _) => return Err(NoVerdict::analysis(path, error)),
    };
    let clock = read.decoded.clock;
    let entries = mapping::entries(
        &analysis,
        clock,
        &decoder::interpretations(info, &read.notes, options, clock),
        check.time_range.and_then(TimeRange::to),
    )
    .map_err(NoVerdict::run)?;
    Ok(FieldMeasurement::Measured(Box::new(Fields {
        container_order,
        entries,
        decoded: read.decoded,
        notes: read.notes,
        state,
        stopped,
    })))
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
        PresentationDecodeError::UnprovedSource(_) | PresentationDecodeError::Prepare(_)
    )
}

/// Why the field model refused a picture, in the words of the summary: the condition the file
/// does not show and what showed it.
fn refusal_words(error: &PresentationDecodeError) -> String {
    match error {
        PresentationDecodeError::UnprovedSource(why) => why.to_string(),
        other => other.to_string(),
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
    progress: &Progress,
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
    progress: &Progress,
    path: &Path,
    pictures: &mut stills::Pictures,
    frames_ahead: usize,
) -> Result<Read, NoVerdict> {
    let mut notes_so_far = Notes::default();
    let mut presentation = video.state();
    let plane_pool = PlanePool::new();
    video.set_plane_pool(plane_pool.clone());
    analyzer.set_plane_pool(plane_pool.clone());
    pictures.set_plane_pool(plane_pool);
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
        let offered = analyzer
            .feed_with_arc_pictures(
                |worker| offer(frames, worker, progress, path),
                |position, frame| pictures.capture_arc(position, frame),
            )
            .map_err(|error| NoVerdict::analysis(path, error))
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
        decoded: offers.decoded(
            video.end(),
            mapping::Grid::of(&notes, video.info().start_timecode.as_ref()),
            notes.first_pass_end,
        )?,
        notes,
        presentation,
        offers_one_frame: offers.frames_offered < 2 && !offers.stopped,
        refused: offers.refused,
    })
}

/// What reading a file gave.
struct Read {
    decoded: Decoded,
    notes: Notes,
    /// The state of the field model, when it prepared the frames.
    presentation: Option<PresentationState>,
    /// Whether the analysis was offered a single frame, which is no video.
    offers_one_frame: bool,
    /// The error that ended reading before the end, after the frames offered.
    refused: Option<PresentationDecodeError>,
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
/// frames end or the analysis has read the margin after its time range.
fn offer(
    frames: impl Iterator<Item = Result<Frame, PresentationDecodeError>>,
    worker: &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
    progress: &Progress,
    path: &Path,
) -> Result<Offers, NoVerdict> {
    let mut first = None;
    let mut first_read = None;
    let mut last = None;
    let mut frames_offered: u64 = 0;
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
        let offered = worker(frame, next).map_err(|error| NoVerdict::analysis(path, error))?;
        if offered == Offered::Ended {
            stopped = true;
            break;
        }
        if offered == Offered::Analysed {
            first_read.get_or_insert(timestamp);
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
    })
}

/// A report written over the input file, or both reports into one file, would destroy what the
/// user has, so the run refuses it before it reads anything.
fn refuse_clashing_report_paths(check: &Check) -> Result<(), NoVerdict> {
    let json = match &check.json {
        Some(Destination::File(path)) => Some(path),
        _ => None,
    };
    for report in json.into_iter().chain(check.html.path()) {
        if same_file(report, &check.file) {
            return Err(NoVerdict::run(format!(
                "{}: a report would be written over the file to check",
                report.display()
            )));
        }
    }
    if let (Some(json), Some(html)) = (json, check.html.path())
        && (json == html || same_file(json, html))
    {
        return Err(reports_in_one_file(html));
    }
    Ok(())
}

fn reports_in_one_file(path: &Path) -> NoVerdict {
    NoVerdict::run(format!(
        "{}: the JSON and the HTML report would be written to one file",
        path.display()
    ))
}

/// A report path whose directory takes no file ends the run before the file to check is read,
/// so an hour of analysis is not thrown away for a path that was wrong from the start. The
/// probe creates the side file the final write makes, in the report's directory, and drops it,
/// which removes it. The report the run writes without being asked is not probed: it falls
/// back to the directory for temporary files already
/// (`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`).
/// `docs/adr/0413-a-report-path-is-checked-before-the-file-is-read.md` records why the probe
/// makes a side file and not the report itself.
fn refuse_unwritable_report_paths(check: &Check) -> Result<(), NoVerdict> {
    let json = match &check.json {
        Some(Destination::File(path)) => Some(("--json", path)),
        _ => None,
    };
    for (option, report) in json
        .into_iter()
        .chain(check.html.path().map(|path| ("--html", path)))
    {
        if report.file_name().is_none() {
            return Err(NoVerdict::before_checking(format!(
                "{option} {}: the path names no file for a report",
                report.display()
            )));
        }
        // Dropping the side file removes it, as an unplaced side file is removed.
        let probe = side_file(report, "", false).map_err(|error| {
            NoVerdict::before_checking(format!(
                "{option} {}: {}",
                report.display(),
                report_reason(report, &error)
            ))
        })?;
        drop(probe);
    }
    Ok(())
}

/// Why a file beside `path` could not be created or moved to `path`, in words that name the
/// report's directory and not the side file the write made: `tempfile` puts that file's path in
/// its error, and the user never asked for it.
fn report_reason(path: &Path, error: &io::Error) -> String {
    let directory = directory_of(path);
    match error.kind() {
        // Windows says a path under a regular file does not exist, where Unix says it is not a
        // directory. The regular file is named in both, so the words are the same.
        io::ErrorKind::NotFound if matches!(directory.metadata(), Ok(entry) if !entry.is_dir()) => {
            format!(
                "cannot create a file in {}: not a directory",
                directory.display()
            )
        }
        io::ErrorKind::NotFound => {
            format!("the directory {} does not exist", directory.display())
        }
        io::ErrorKind::PermissionDenied => {
            format!(
                "cannot create a file in {}: permission denied",
                directory.display()
            )
        }
        io::ErrorKind::NotADirectory => {
            format!(
                "cannot create a file in {}: not a directory",
                directory.display()
            )
        }
        _ => format!(
            "cannot save the report in {}: {}",
            directory.display(),
            error_words(error)
        ),
    }
}

/// The words of `error` without the path `tempfile` adds for the side file it tried to make.
fn error_words(error: &io::Error) -> String {
    error
        .to_string()
        .split(" at path \"")
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn same_file(one: &Path, other: &Path) -> bool {
    match (resolved(one), resolved(other)) {
        (Some(one), Some(other)) => one == other,
        _ => false,
    }
}

/// The canonical form of `path`, or for a file that does not exist yet, of its directory with
/// its name. `None` when neither exists.
fn resolved(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    Some(
        directory_of(path)
            .canonicalize()
            .ok()?
            .join(path.file_name()?),
    )
}

/// The directory `path` names its file in: the current one for a bare name.
fn directory_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// What a run says of a file whose bytes changed under it.
const CHANGED: &str = "the file changed while seizurecheck read it. Check it again once no \
                       program writes to it";

/// Reads the file again and gives no verdict when its bytes are no longer the ones the
/// fingerprint was taken of: the analysis or the still frames may then have read another file.
fn unchanged(path: &Path, input: &InputFile) -> Result<(), NoVerdict> {
    let again = input_file(path)?;
    if again.size_bytes == input.size_bytes && again.sha3_256 == input.sha3_256 {
        Ok(())
    } else {
        Err(NoVerdict::unfinished(path, CHANGED))
    }
}

/// Background SHA3-256 unchanged-file verification overlapped with cached still collection,
/// report construction, and JSON/HTML serialization once all reads of the input file are
/// confirmed complete.
struct PendingUnchanged {
    cancel: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<Result<(), NoVerdict>>>,
    sync_result: Option<Result<(), NoVerdict>>,
}

impl PendingUnchanged {
    fn start(path: &Path, input: &InputFile) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let bg_path = path.to_path_buf();
        let expected_size = input.size_bytes;
        let expected_digest = input.sha3_256;
        let bg_cancel = Arc::clone(&cancel);
        if let Ok(handle) = thread::Builder::new().spawn(move || {
            let (name, file) = open_input_file(&bg_path)?;
            let again = hash_open_file_cancellable(&bg_path, name, file, Some(&bg_cancel))?;
            if again.size_bytes == expected_size && again.sha3_256 == expected_digest {
                Ok(())
            } else {
                Err(NoVerdict::unfinished(&bg_path, CHANGED))
            }
        }) {
            Self {
                cancel,
                handle: Some(handle),
                sync_result: None,
            }
        } else {
            Self {
                cancel,
                handle: None,
                sync_result: Some(unchanged(path, input)),
            }
        }
    }

    fn finish(mut self) -> Result<(), NoVerdict> {
        if let Some(handle) = self.handle.take() {
            handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        } else {
            self.sync_result.take().unwrap_or(Ok(()))
        }
    }
}

impl Drop for PendingUnchanged {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            self.cancel.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
    }
}

fn open_input_file(path: &Path) -> Result<(String, File), NoVerdict> {
    // Opening a named pipe waits for a writer. Follow links here so /dev/stdin
    // still works when the shell redirected a regular file.
    let metadata = path.metadata().map_err(|error| {
        let reason = if error.kind() == io::ErrorKind::NotFound {
            "the file does not exist. Check its folder and its name".to_owned()
        } else {
            format!("cannot check the file type: {error}")
        };
        NoVerdict::unfinished(path, reason)
    })?;
    if !metadata.is_file() {
        return Err(NoVerdict::unfinished(
            path,
            "expected a regular file. seizurecheck reads the video several times and cannot \
             use a pipe or device. Save the video to a file and check that file",
        ));
    }
    let name = path
        .file_name()
        .ok_or_else(|| NoVerdict::unfinished(path, "the path names no file"))?
        .to_string_lossy()
        .into_owned();
    Ok((name, open_video(path)?))
}

fn open_video(path: &Path) -> Result<File, NoVerdict> {
    File::open(path)
        .map_err(|error| NoVerdict::unfinished(path, format!("cannot open the video: {error}")))
}

fn hash_open_file(path: &Path, name: String, file: File) -> Result<InputFile, NoVerdict> {
    hash_open_file_cancellable(path, name, file, None)
}

fn hash_open_file_cancellable(
    path: &Path,
    name: String,
    mut file: File,
    cancel: Option<&AtomicBool>,
) -> Result<InputFile, NoVerdict> {
    let mut hasher = Sha3_256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut size: u64 = 0;
    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(NoVerdict::unfinished(path, "input hashing cancelled"));
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(NoVerdict::unfinished(
                    path,
                    format!("cannot read the video: {error}"),
                ));
            }
        };
        hasher.update(&buffer[..read]);
        size += u64::try_from(read).expect("a read fits in 64 bits");
    }
    Ok(InputFile {
        name,
        size_bytes: size,
        sha3_256: Sha3Digest(hasher.finalize().into()),
    })
}

/// The input file by its name, size and SHA3-256 fingerprint.
fn input_file(path: &Path) -> Result<InputFile, NoVerdict> {
    let (name, file) = open_input_file(path)?;
    hash_open_file(path, name, file)
}

/// The still frames of the failures of `entries`: the first frame of each failure and, when it
/// lasts more than one frame, its last frame after it, both outlined where its display focus,
/// its window, its flash area or its pattern is. Failures found in the fields follow those
/// `frames_before` found in the frames in each rule set's list. Why the last frame:
/// `docs/adr/0454-a-failure-shows-its-first-and-its-last-frame.md`.
fn wanted_stills(
    entries: &[Entry],
    frames_before: Option<&[Entry]>,
    clock: Clock,
) -> Result<Vec<Wanted>, mapping::MappingError> {
    let mut wanted = Vec::new();
    for (position, entry) in entries.iter().enumerate() {
        let offset = frames_before
            .and_then(|before| before.get(position))
            .map_or(0, |before| before.result.failures.len());
        for (index, still) in entry.stills.iter().enumerate() {
            for frame in frames_shown(still) {
                wanted.push(Wanted {
                    rule_set: entry.result.id.clone(),
                    failure: offset + index,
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

/// Where the automatic HTML report went, or why it went nowhere.
type AutomaticPlaced = Result<PathBuf, String>;

/// Writes the report files, then the automatic HTML report, then what `standard_output` makes of
/// where that report went, the summary or the JSON report, to standard output. Each file is
/// written beside its destination first and moved into place once every file asked for is
/// complete. When any of it fails, the files this run wrote are removed, so a run without a
/// verdict leaves no report. The automatic report was not asked for, so a directory that takes no
/// file costs the run its report but never its verdict
/// (`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`).
fn write_everything(
    files: Vec<(PathBuf, OutputContent)>,
    mut automatic: Option<Automatic<'_>>,
    standard_output: impl FnOnce(Option<AutomaticPlaced>) -> String,
    colour: anstream::ColorChoice,
) -> Result<(), NoVerdict> {
    let mut placed: Vec<(PathBuf, File)> = Vec::new();
    let result = (|| {
        // A side file that is not moved into place is removed when it is dropped.
        let mut beside: Vec<(PathBuf, NamedTempFile)> = Vec::with_capacity(files.len());
        for (path, content) in files {
            let file = match content {
                #[cfg(all(test, unix))]
                OutputContent::Text(text) => written_beside(&path, &text)?,
                OutputContent::Prepared(prepared) => prepared?,
            };
            beside.push((path, file));
        }
        for (path, file) in beside {
            if names_a_placed_report(&path, &placed).map_err(|error| cannot_write(&path, &error))? {
                return Err(reports_in_one_file(&path));
            }
            let report = persist(file, &path).map_err(|error| cannot_write(&path, &error.error))?;
            placed.push((path, report));
        }
        let automatic = automatic
            .as_mut()
            .map(|automatic| place_automatic(automatic, &mut placed));
        let text = standard_output(automatic);
        // anstream keeps the summary's styles for a terminal that shows them, with NO_COLOR
        // unset, and strips them otherwise; on Windows it turns the console's colours on. auto
        // colours a terminal only, so CLICOLOR_FORCE colours no pipe.
        let stdout = io::stdout().lock();
        let colour = if colour == anstream::ColorChoice::Auto && !stdout.is_terminal() {
            anstream::ColorChoice::Never
        } else {
            colour
        };
        let mut out = anstream::AutoStream::new(stdout, colour);
        write_out(&mut out, &text)
            .map_err(|error| NoVerdict::run(format!("cannot write to standard output: {error}")))
    })();
    if result.is_err() {
        for (path, _) in placed {
            let _ = std::fs::remove_file(path);
        }
    }
    result
}

/// Places the automatic report in the working directory, or in the directory for temporary files
/// when the working directory takes no file, and adds it to `placed`. Gives where it went, or why
/// neither directory took it. A directory whose entry of that name is the file checked or a report
/// this run placed is passed over, so the report never replaces either.
fn place_automatic(
    automatic: &mut Automatic<'_>,
    placed: &mut Vec<(PathBuf, File)>,
) -> AutomaticPlaced {
    let mut reasons = Vec::new();
    // The temporary directory is often shared, and the report shows stills of the video, so
    // there it is readable by its owner alone.
    let mut prepared_primary = automatic.prepared_primary.take();
    let mut fallback_copy: Option<NamedTempFile> = None;
    let candidates = [
        (automatic.name.clone(), false),
        (std::env::temp_dir().join(&automatic.name), true),
    ];
    for (idx, (path, private)) in candidates.into_iter().enumerate() {
        let prepared = if idx == 0 {
            prepared_primary.take()
        } else {
            None
        };
        match place_one(
            &path,
            private,
            prepared,
            &mut fallback_copy,
            automatic,
            placed,
        ) {
            Ok(report) => {
                placed.push((path.clone(), report));
                return Ok(path);
            }
            Err(reason) => reasons.push(reason),
        }
    }
    Err(reasons.join("; "))
}

/// Writes the automatic report to `path`, or says why it can't.
fn place_one(
    path: &Path,
    private: bool,
    prepared: Option<io::Result<NamedTempFile>>,
    fallback_copy: &mut Option<NamedTempFile>,
    automatic: &Automatic<'_>,
    placed: &[(PathBuf, File)],
) -> Result<File, String> {
    if same_file(path, automatic.input)
        || names_a_placed_report(path, placed).map_err(|error| reason(path, &error))?
    {
        if let Some(Ok(file)) = prepared {
            *fallback_copy = Some(file);
        }
        return Err(format!(
            "{}: names the file checked or another report",
            path.display()
        ));
    }
    let file = match prepared {
        Some(result) => result,
        None => {
            if let Some(src) = fallback_copy.as_mut() {
                side_file_stream(path, private, |writer| {
                    src.as_file_mut().seek(io::SeekFrom::Start(0))?;
                    io::copy(src.as_file_mut(), writer)?;
                    Ok(())
                })
            } else if let Some(writer) = automatic.writer.as_deref() {
                side_file_stream(path, private, writer)
            } else {
                unreachable!("automatic report has either prepared file or writer")
            }
        }
    };
    match persist(file.map_err(|error| reason(path, &error))?, path) {
        Ok(persisted) => Ok(persisted),
        Err(persist_err) => {
            let msg = reason(path, &persist_err.error);
            if fallback_copy.is_none() {
                *fallback_copy = Some(persist_err.file);
            }
            Err(msg)
        }
    }
}

fn reason(path: &Path, error: &io::Error) -> String {
    format!("{}: {}", path.display(), report_reason(path, error))
}

/// Whether `path` names a report this run already placed, as two paths that differ only in case
/// do on a file system that ignores case. Before the first report is in place neither path names
/// a file, so the check before reading cannot see it
/// (`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`).
/// A link at `path` is not followed, since the rename replaces the link itself. An error other
/// than a missing `path` is returned, so the second report is not placed unchecked.
fn names_a_placed_report(path: &Path, placed: &[(PathBuf, File)]) -> io::Result<bool> {
    if placed.is_empty() {
        return Ok(false);
    }
    let entry = match std::fs::symlink_metadata(path) {
        Ok(entry) => entry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if entry.file_type().is_symlink() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        for (_, report) in placed {
            let report = report.metadata()?;
            if (report.dev(), report.ino()) == (entry.dev(), entry.ino()) {
                return Ok(true);
            }
        }
        Ok(false)
    }
    // Standard Rust gives no file identity on Windows, so there the canonical paths are compared.
    #[cfg(not(unix))]
    {
        let canonical = path.canonicalize()?;
        for (earlier, _) in placed {
            if earlier.canonicalize()? == canonical {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Writes `content` to a file beside `path`, to be moved there. The file is created new under a
/// name no file had, so a file or a link that is already in the directory is never written
/// through. Its name, `.` and six random characters before `.seizurecheck-partial`, does not
/// depend on the report's, so a report name as long as the file system allows still fits
/// (`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`).
fn written_beside(path: &Path, content: &str) -> Result<NamedTempFile, NoVerdict> {
    if path.file_name().is_none() {
        return Err(NoVerdict::run(format!(
            "{}: the path names no file for a report",
            path.display()
        )));
    }
    side_file(path, content, false).map_err(|error| cannot_write(path, &error))
}

fn written_beside_stream(
    path: &Path,
    write: &dyn Fn(&mut dyn io::Write) -> io::Result<()>,
) -> Result<NamedTempFile, NoVerdict> {
    if path.file_name().is_none() {
        return Err(NoVerdict::run(format!(
            "{}: the path names no file for a report",
            path.display()
        )));
    }
    side_file_stream(path, false, write).map_err(|error| cannot_write(path, &error))
}

/// The side file of [`written_beside`], for a `path` that names a file. A `private` one is
/// readable by its owner alone.
fn side_file(path: &Path, content: &str, private: bool) -> io::Result<NamedTempFile> {
    side_file_stream(path, private, |writer| writer.write_all(content.as_bytes()))
}

/// Streams a report into a new temporary file beside `path` via an 8 MiB [`BufWriter`].
fn side_file_stream(
    path: &Path,
    private: bool,
    write: impl FnOnce(&mut dyn io::Write) -> io::Result<()>,
) -> io::Result<NamedTempFile> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".").suffix(".seizurecheck-partial");
    // The report gets the permissions any new file gets under the user's umask, as from
    // `std::fs::write`, not the owner-only ones tempfile gives a temporary file.
    #[cfg(unix)]
    if !private {
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    }
    // Windows gives a new file the permissions of its directory.
    #[cfg(not(unix))]
    let _ = private;
    let file = builder.tempfile_in(verbatim(directory_of(path))?)?;
    let mut writer = BufWriter::with_capacity(8 << 20, file);
    write(&mut writer)?;
    writer.flush()?;
    writer.into_inner().map_err(io::IntoInnerError::into_error)
}

/// Moves the side file `file` onto `path`, replacing a file or link there, and gives the file
/// now at `path`. On Windows the destination is the verbatim form of `path`: tempfile 3.27.0's
/// `persist` clears the temporary attribute and calls `MoveFileExW` with the paths as given,
/// without the `\\?\` prefix `std::fs::rename` adds, so a destination over 260 UTF-16 code
/// units would fail there (`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`).
fn persist(file: NamedTempFile, path: &Path) -> Result<File, tempfile::PersistError<File>> {
    match verbatim(path) {
        Ok(destination) => file.persist(destination),
        Err(error) => Err(tempfile::PersistError { error, file }),
    }
}

/// `path` in the form tempfile's paths need on Windows: absolute, with the `\\?\` verbatim
/// prefix `std` adds before its own file operations, so `persist`'s `MoveFileExW` and its
/// clearing of the temporary attribute reach past the 260-code-unit limit. The side file is
/// created in the verbatim directory for the same reason, because `persist` names it too.
/// Elsewhere `path` itself.
#[cfg(windows)]
fn verbatim(path: &Path) -> io::Result<PathBuf> {
    use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};

    let absolute = std::path::absolute(path)?;
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().collect();
    Ok(PathBuf::from(std::ffi::OsString::from_wide(
        &with_verbatim_prefix(&wide),
    )))
}

#[cfg(not(windows))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "off Windows the path is its own verbatim form, and the signature matches the Windows one"
)]
fn verbatim(path: &Path) -> io::Result<PathBuf> {
    Ok(path.to_path_buf())
}

/// The verbatim form of an absolute Windows path in UTF-16 code units, as `std` makes it for
/// its file operations: `\\?\` before a drive path, `\\?\UNC\` before a UNC path, a device
/// path `\\.\` with the `\\?\` prefix in its place, and a path that already has a verbatim
/// prefix unchanged. A path with none of these prefixes is unchanged.
#[cfg(any(windows, test))]
fn with_verbatim_prefix(absolute: &[u16]) -> Vec<u16> {
    const SEPARATOR: u16 = b'\\' as u16;
    const QUERY: u16 = b'?' as u16;
    const DOT: u16 = b'.' as u16;
    const COLON: u16 = b':' as u16;
    const VERBATIM: &[u16] = &[SEPARATOR, SEPARATOR, QUERY, SEPARATOR];
    const NT: &[u16] = &[SEPARATOR, QUERY, QUERY, SEPARATOR];
    const DEVICE: &[u16] = &[SEPARATOR, SEPARATOR, DOT, SEPARATOR];
    const UNC: &[u16] = &[SEPARATOR, SEPARATOR];
    const UNC_VERBATIM: &[u16] = &[
        SEPARATOR,
        SEPARATOR,
        QUERY,
        SEPARATOR,
        b'U' as u16,
        b'N' as u16,
        b'C' as u16,
        SEPARATOR,
    ];
    if absolute.starts_with(VERBATIM) || absolute.starts_with(NT) {
        return absolute.to_vec();
    }
    if absolute.starts_with(DEVICE) {
        let mut verbatim = VERBATIM.to_vec();
        verbatim.extend_from_slice(&absolute[DEVICE.len()..]);
        return verbatim;
    }
    if absolute.starts_with(UNC) {
        let mut verbatim = UNC_VERBATIM.to_vec();
        verbatim.extend_from_slice(&absolute[UNC.len()..]);
        return verbatim;
    }
    if matches!(absolute, [_, COLON, SEPARATOR, ..]) {
        let mut verbatim = VERBATIM.to_vec();
        verbatim.extend_from_slice(absolute);
        return verbatim;
    }
    absolute.to_vec()
}

fn cannot_write(path: &Path, error: &io::Error) -> NoVerdict {
    NoVerdict::run(format!(
        "cannot write the report {}: {}",
        path.display(),
        report_reason(path, error)
    ))
}

#[cfg(test)]
mod tests {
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
    fn one_standard_uses_pattern_bounds_only_when_the_full_reserve_fits() {
        use std::num::NonZeroUsize;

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
        // For 128 pixels at 61 fps, count 160 MB plus 54 shared bytes and
        // the rule's flashing allowance per pixel. Parallel analysis reserves
        // twice that estimate plus 832 bytes per pixel for queued work.
        assert_eq!((format.width, format.height), (16, 8));
        let cases = [
            ("wcag-2-3-1", 160_036_352, 320_179_200, false),
            ("trace", 160_021_632, 320_149_760, false),
            ("iso-9241-391", 160_063_232, 320_232_960, true),
            ("itu-r-bt1702", 160_060_672, 320_227_840, true),
            ("ofcom", 160_067_712, 320_241_920, true),
            ("nhk-jba", 160_064_512, 320_235_520, true),
        ];
        assert_eq!(cases.len(), crate::mapping::offered_rule_sets().len());
        for (id, estimate, reserve, eligible) in cases {
            let args = ["--rule-set", id, "--threads", "4", "--to", "1", "video"].map(Into::into);
            let super::Request::Check(mut check) = super::arguments::parse(&args) else {
                panic!("the command accepts {id}");
            };
            let range = check.time_range.take().expect("--to limits the check");
            let uses_bounds = |check: &super::Check, format, parallel| {
                let (mut analyzer, _) =
                    super::analyzer_for(check, format, &info, parallel).expect("analyzer starts");
                // Only the whole-picture bounds pass needs a retry when given a range
                // after construction. This distinguishes the passes before decoding.
                assert!(analyzer.resolved());
                crate::time_range::limit(&mut analyzer, range, &check.rule_sets)
                    .expect("valid range");
                !analyzer.resolved()
            };
            check.memory = Some(estimate);
            assert_eq!(super::memory_fit(&check, &info, 1), Fit::Enough, "{id}");
            assert!(!uses_bounds(&check, format, true), "{id}");
            check.memory = Some(reserve - 1);
            assert!(!uses_bounds(&check, format, true), "{id}");
            check.memory = Some(reserve);
            assert_eq!(uses_bounds(&check, format, true), eligible, "{id}");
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

    use std::path::PathBuf;

    use seizurecheck_decode::Backdrop;

    use super::{
        field_memory_warning, frames_shown, input_file, report_reason, same_file, unchanged,
    };
    #[cfg(unix)]
    use super::{names_a_placed_report, write_everything};
    use crate::memory::Fit;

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
        let args = [
            "--threads".into(),
            "1".into(),
            "--no-html".into(),
            path.into_os_string(),
        ];
        let super::Request::Check(check) = super::arguments::parse(&args) else {
            panic!("the command accepts the video without --memory");
        };
        let refusal = super::check_with_progress(&check, &super::Progress::silent(), || {
            Some(100 * crate::memory::MEGABYTE)
        })
        .expect_err("even the fixed 160 MB exceeds the available 100 MB");

        assert!(
            refusal.to_string().contains("0.1 GB are available"),
            "{refusal}"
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
            "seizurecheck: the field check did not record how it reconstructed the pictures. There is no verdict, and no report was written."
        );
        assert_eq!(
            missing_time.to_string(),
            "seizurecheck: the field check has no recorded end time. There is no verdict, and no report was written."
        );
    }

    #[test]
    fn the_frame_and_field_checks_need_the_same_number_of_rule_sets() {
        let (_, _, frames) = crate::mapping::tests::flash_entries();
        let error = super::both_ways(&frames, &[]).expect_err("missing field results");
        assert_eq!(
            error.to_string(),
            "seizurecheck: the frame and field checks used different numbers of rule sets, 1 for frames and 0 for fields. There is no verdict, and no report was written."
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
    fn a_file_that_changed_since_its_fingerprint_gives_no_verdict() {
        let path = scratch("a_file_that_changed_since_its_fingerprint").join("video");
        std::fs::write(&path, b"first bytes").expect("written");
        let input = input_file(&path).expect("read");

        assert!(unchanged(&path, &input).is_ok());
        std::fs::write(&path, b"other bytes").expect("written");
        let error = unchanged(&path, &input).expect_err("the bytes changed");
        assert!(error.to_string().contains("changed"), "{error}");
    }

    #[test]
    fn a_file_that_is_still_being_copied_is_not_refused() {
        let path = scratch("a_file_that_is_still_being_copied").join("video");
        std::fs::write(&path, b"the first half").expect("written");
        let input = input_file(&path).expect("read");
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

    /// Two paths that come to name one file once the first report is in place, here through a
    /// link to the directory, as two paths that differ only in case do on a file system that
    /// ignores case: the second report is not placed and the first is removed.
    #[cfg(unix)]
    #[test]
    fn a_report_whose_path_names_one_already_placed_gives_no_verdict() {
        let directory = scratch("a_report_whose_path_names_one_already_placed");
        let alias = directory.join("alias");
        std::os::unix::fs::symlink(&directory, &alias).expect("the link is made");
        let json = directory.join("report");
        let html = alias.join("report");

        let result = write_everything(
            vec![
                (json.clone(), super::OutputContent::Text("{}".to_owned())),
                (
                    html.clone(),
                    super::OutputContent::Text("<html>".to_owned()),
                ),
            ],
            None,
            |_| String::new(),
            anstream::ColorChoice::Never,
        );

        assert_eq!(
            result.expect_err("no verdict").to_string(),
            format!(
                "seizurecheck: {}: the JSON and the HTML report would be written to one file. \
                 There is no verdict, and no report was written.",
                html.display()
            )
        );
        let left: Vec<_> = std::fs::read_dir(&directory)
            .expect("the directory is read")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(left, ["alias"]);
    }

    /// A path that cannot be looked up, here because a file stands where a directory should be,
    /// is an error, not a path that names no placed report.
    #[cfg(unix)]
    #[test]
    fn a_report_path_that_cannot_be_looked_up_is_an_error() {
        let directory = scratch("a_report_path_that_cannot_be_looked_up");
        let json = directory.join("report.json");
        std::fs::write(&json, "{}").expect("the report is written");
        let placed = [(json.clone(), std::fs::File::open(&json).expect("opened"))];

        let error = names_a_placed_report(&json.join("report.html"), &placed)
            .expect_err("a file is not a directory");

        assert_eq!(error.kind(), std::io::ErrorKind::NotADirectory);
    }

    #[test]
    fn a_report_error_names_the_directory_and_keeps_the_system_reason() {
        let path = PathBuf::from("reports").join("index.html");
        let error = std::io::Error::other(r#"disk full at path "reports/temporary""#);
        assert_eq!(
            report_reason(&path, &error),
            "cannot save the report in reports: disk full"
        );
    }

    #[test]
    fn opening_a_file_removed_after_the_type_check_names_the_failed_operation() {
        let path = scratch("removed_after_the_type_check").join("missing.mp4");
        let reason = std::fs::File::open(&path).expect_err("no such video");
        assert_eq!(
            super::open_video(&path)
                .expect_err("opening fails")
                .to_string(),
            format!(
                "seizurecheck: {}: cannot open the video: {reason}. There is no verdict.",
                path.display()
            )
        );
    }

    #[test]
    fn a_read_failure_names_the_video_and_keeps_the_system_reason() {
        let path = scratch("a_read_failure_names_the_video").join("write-only");
        let file = std::fs::File::create(&path).expect("create a write-only file");
        let error = super::hash_open_file(&path, "write-only".to_owned(), file)
            .expect_err("reading a write-only file fails");
        assert!(error.to_string().starts_with(&format!(
            "seizurecheck: {}: cannot read the video: ",
            path.display()
        )));
    }

    /// A path under a regular file takes no file, and the words say so: Windows reports that
    /// path as missing, where Unix reports it as not a directory.
    #[test]
    fn a_report_under_a_regular_file_says_that_no_file_can_be_created() {
        let directory = scratch("a_report_under_a_regular_file_says_that_no_file_can_be_created");
        let regular_file = directory.join("file.txt");
        std::fs::write(&regular_file, "kept\n").expect("the regular file is written");

        assert_eq!(
            report_reason(
                &regular_file.join("report.json"),
                &std::io::Error::from(std::io::ErrorKind::NotFound)
            ),
            format!(
                "cannot create a file in {}: not a directory",
                regular_file.display()
            )
        );

        let missing = directory.join("missing");
        assert_eq!(
            report_reason(
                &missing.join("report.json"),
                &std::io::Error::from(std::io::ErrorKind::NotFound)
            ),
            format!("the directory {} does not exist", missing.display())
        );
    }

    #[test]
    fn two_spellings_of_a_path_that_does_not_exist_yet_are_one_file() {
        let directory = scratch("two_spellings_of_a_path_that_does_not_exist_yet");
        std::fs::create_dir(directory.join("sub")).expect("the directory is created");

        assert!(same_file(
            &directory.join("report"),
            &directory.join("sub").join("..").join("report")
        ));
        assert!(!same_file(
            &directory.join("report"),
            &directory.join("other")
        ));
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
    fn three_way_parallel_finalize_writes_both_reports_and_cleans_up_on_unchanged_error() {
        let directory = scratch("three_way_parallel_finalize");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let video = directory.join("clip.apng");
        std::fs::copy(&fixture, &video).expect("fixture copied");
        let json_path = directory.join("out.json");
        let html_path = directory.join("out.html");

        let args = [
            std::ffi::OsString::from("--json"),
            json_path.as_os_str().to_os_string(),
            std::ffi::OsString::from("--html"),
            html_path.as_os_str().to_os_string(),
            video.as_os_str().to_os_string(),
        ];
        let crate::arguments::Request::Check(check) = crate::arguments::parse(&args) else {
            panic!("expected Check request");
        };
        let code = super::check(&check).expect("check succeeds");
        assert!(
            code == 0 || code == 1,
            "expected verdict exit code, got {code}"
        );
        let json_text = std::fs::read_to_string(&json_path).expect("json report written");
        let html_text = std::fs::read_to_string(&html_path).expect("html report written");
        assert!(json_text.contains("\"sha3_256\""));
        assert!(html_text.contains("<!DOCTYPE html>") || html_text.contains("<!doctype html>"));

        // Ensure no partial temp files remain in the output directory.
        let partials: Vec<_> = std::fs::read_dir(&directory)
            .expect("read_dir")
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains(".seizurecheck-partial")
            })
            .collect();
        assert!(partials.is_empty(), "leftover partial files: {partials:?}");
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end test covering PendingUnchanged, Pictures::finish_and_check_all, and HTML/--no-html parity"
    )]
    fn early_pending_unchanged_and_has_all_stills_preserve_integrity_and_exact_outputs() {
        let directory = scratch("early_pending_unchanged_and_has_all_stills");
        let path = directory.join("sample.bin");
        let payload: Vec<u8> = (0_usize..(2 << 20) + 77)
            .map(|i| u8::try_from(i % 241).expect("remainder fits in u8"))
            .collect();
        std::fs::write(&path, &payload).expect("payload written");

        let input = input_file(&path).expect("initial hash");
        // Unchanged file succeeds via background PendingUnchanged.
        super::PendingUnchanged::start(&path, &input)
            .finish()
            .expect("unchanged file verifies ok");

        // Dropping an unfinished PendingUnchanged cancels and joins cleanly.
        let cancelled = super::PendingUnchanged::start(&path, &input);
        drop(cancelled);

        // Modifying the file before PendingUnchanged runs produces the exact same error as unchanged().
        std::fs::write(&path, b"tampered-bytes").expect("tampered");
        let bg_err = super::PendingUnchanged::start(&path, &input)
            .finish()
            .expect_err("tampered file must fail verification");
        let sync_err = unchanged(&path, &input).expect_err("sync unchanged must fail");
        assert_eq!(bg_err.to_string(), sync_err.to_string());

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

        let mut pics = crate::stills::Pictures::new(16 << 20);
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
        let mut pics = crate::stills::Pictures::new(16 << 20);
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

        // End-to-end check: full HTML+JSON and `--no-html`+JSON produce bit-identical JSON.
        let json_html = directory.join("with_html.json");
        let html_out = directory.join("with_html.html");
        let json_no_html = directory.join("no_html.json");
        let args_html = [
            std::ffi::OsString::from("--json"),
            json_html.as_os_str().to_os_string(),
            std::ffi::OsString::from("--html"),
            html_out.as_os_str().to_os_string(),
            video_path.as_os_str().to_os_string(),
        ];
        let crate::arguments::Request::Check(check_html) = crate::arguments::parse(&args_html)
        else {
            panic!("expected Check request");
        };
        let code_html = super::check(&check_html).expect("check with html succeeds");

        let args_no_html = [
            std::ffi::OsString::from("--no-html"),
            std::ffi::OsString::from("--json"),
            json_no_html.as_os_str().to_os_string(),
            video_path.as_os_str().to_os_string(),
        ];
        let crate::arguments::Request::Check(check_no_html) =
            crate::arguments::parse(&args_no_html)
        else {
            panic!("expected Check request");
        };
        let code_no_html = super::check(&check_no_html).expect("check without html succeeds");
        assert_eq!(code_html, code_no_html);
        assert_eq!(
            std::fs::read_to_string(&json_html).expect("read json_html"),
            std::fs::read_to_string(&json_no_html).expect("read json_no_html"),
            "JSON output must be bit-identical across early-unchanged HTML and no-HTML paths"
        );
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

    struct ScheduleExpect {
        args: &'static [&'static str],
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
        use std::ffi::OsString;

        let gib = 1024_u64 * 1024 * 1024;
        let owned: Vec<OsString> = expect.args.iter().map(OsString::from).collect();
        let super::Request::Check(check) = super::arguments::parse(&owned) else {
            panic!("valid check arguments: {:?}", expect.args);
        };
        let (analyzer, _, frames_ahead) =
            super::analyzer_for_with(&check, format, info, true, Some(expect.ram_gib * gib))
                .expect("analyzer builds");
        let label = format!("{:?} @ {}G", expect.args, expect.ram_gib);
        assert_eq!(analyzer.uses_bounds_pass(), expect.bounds, "{label}");
        assert_eq!(frames_ahead, expect.ahead, "{label}");
        assert_eq!(analyzer.queue_capacity(), expect.qcap, "{label}");
        assert!(analyzer.pattern_workers() >= expect.min_workers, "{label}");
        if let Some(exact) = expect.exact_workers {
            assert_eq!(analyzer.pattern_workers(), exact, "{label}");
        }
        assert_eq!(analyzer.recent_budget(), expect.budget, "{label}");
    }

    /// Guards high-core CLI scheduling through the production memory-reserve and configuration
    /// path (`analyzer_for_with`) across 24, 12 and 4 threads: large lookahead queues, bounded
    /// pattern-worker grants, in-memory replay windows, time-range fallback and concurrent replay
    /// worker counts for 1080p25 feature films.
    #[test]
    fn cli_parallel_schedule_allocates_workers_queues_and_replay_window_for_1080p() {
        let (format, info) = fixture_1080p25_info();
        let window = usize::try_from(1920_u64 * 1080 * 6 * 256).expect("window fits");
        let cases = [
            // 24t all-six: 32 GiB (>18.09 GiB), 16 GiB (15.40..18.09 GiB), 8 GiB (<15.40 GiB).
            ScheduleExpect {
                args: &["--threads", "24", "f"],
                ram_gib: 32,
                bounds: true,
                ahead: 128,
                qcap: 128,
                min_workers: 8,
                exact_workers: Some(8),
                budget: window,
            },
            ScheduleExpect {
                args: &["--threads", "24", "f"],
                ram_gib: 16,
                bounds: true,
                ahead: 8,
                qcap: 16,
                min_workers: 8,
                exact_workers: Some(8),
                budget: window,
            },
            ScheduleExpect {
                args: &["--threads", "24", "f"],
                ram_gib: 8,
                bounds: false,
                ahead: 8,
                qcap: 16,
                min_workers: 0,
                exact_workers: Some(0),
                budget: 0,
            },
            // 24t and 12t Ofcom: set_pattern_workers upgrades from 2 to 8 (24t) and 6 (12t).
            ScheduleExpect {
                args: &["--rule-set", "ofcom", "--threads", "24", "f"],
                ram_gib: 16,
                bounds: true,
                ahead: 128,
                qcap: 128,
                min_workers: 8,
                exact_workers: Some(8),
                budget: window,
            },
            ScheduleExpect {
                args: &["--rule-set", "ofcom", "--threads", "12", "f"],
                ram_gib: 16,
                bounds: true,
                ahead: 128,
                qcap: 128,
                min_workers: 6,
                exact_workers: Some(6),
                budget: window,
            },
            // 12t all-six (8..15 range), 4t all-six (minimum parallel pass), and time-range fallback.
            ScheduleExpect {
                args: &["--threads", "12", "f"],
                ram_gib: 24,
                bounds: true,
                ahead: 128,
                qcap: 128,
                min_workers: 2,
                exact_workers: None,
                budget: window,
            },
            ScheduleExpect {
                args: &["--threads", "4", "f"],
                ram_gib: 32,
                bounds: true,
                ahead: 128,
                qcap: 128,
                min_workers: 2,
                exact_workers: Some(2),
                budget: 0,
            },
            ScheduleExpect {
                args: &["--threads", "24", "--to", "60", "f"],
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
        assert_eq!(super::replay_worker_count(24), Some(4));
        assert_eq!(super::replay_worker_count(12), Some(2));
        assert_eq!(super::replay_worker_count(4), None);
    }

    /// The `\\?\` form of a Windows absolute path, as wide units in and out, so the cases run on
    /// every platform.
    fn verbatim_of(absolute: &str) -> String {
        let wide: Vec<u16> = absolute.encode_utf16().collect();
        String::from_utf16(&super::with_verbatim_prefix(&wide)).expect("the path is text")
    }

    #[test]
    fn a_windows_drive_path_gets_the_verbatim_prefix() {
        assert_eq!(
            verbatim_of(r"C:\some\report.json"),
            r"\\?\C:\some\report.json"
        );
    }

    #[test]
    fn a_windows_unc_path_gets_the_unc_verbatim_prefix() {
        assert_eq!(
            verbatim_of(r"\\server\share\report.json"),
            r"\\?\UNC\server\share\report.json"
        );
    }

    #[test]
    fn a_windows_device_path_gets_the_verbatim_prefix() {
        assert_eq!(verbatim_of(r"\\.\C:\report.json"), r"\\?\C:\report.json");
    }

    #[test]
    fn an_already_verbatim_windows_path_is_unchanged() {
        assert_eq!(verbatim_of(r"\\?\C:\report.json"), r"\\?\C:\report.json");
        assert_eq!(verbatim_of(r"\??\C:\report.json"), r"\??\C:\report.json");
    }

    #[test]
    fn a_windows_path_without_a_recognised_prefix_is_unchanged() {
        assert_eq!(verbatim_of(r"\report.json"), r"\report.json");
        assert_eq!(verbatim_of("report.json"), "report.json");
    }
}
