//! One run of the command: read the arguments, check the file, write the reports and the
//! summary, and give the exit code.
//!
//! Every output is built in memory first. The reports are written only once the whole file was
//! analysed and every report was built, and a failure while writing removes what this run wrote,
//! so a run with exit code 2 leaves no report behind.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use seizurecheck_core::analysis::{Analysis, AnalysisError, Offered, not_checked};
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
use crate::mapping::{self, Clock, Entry};
use crate::memory;
use crate::no_verdict::{EXIT_FAIL, EXIT_NO_VERDICT, EXIT_PASS, NoVerdict};
use crate::progress::Progress;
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
        Request::Refused(message) => {
            let _ = io::stderr().write_all(message.as_bytes());
            EXIT_NO_VERDICT
        }
        Request::Check(check) => match self::check(&check) {
            Ok(code) => code,
            Err(no_verdict) => {
                let _ = writeln!(io::stderr(), "{no_verdict}");
                EXIT_NO_VERDICT
            }
        },
    }
}

/// Prints help or the version: exit code 0 once all of it is out, else 2.
fn print(text: &str) -> u8 {
    let mut out = io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => EXIT_PASS,
        Err(error) => {
            let _ = writeln!(
                io::stderr(),
                "seizurecheck: cannot write to standard output: {error}"
            );
            EXIT_NO_VERDICT
        }
    }
}

/// How many decoded frames wait for the analysis at most. The analysis holds the frame it analyses
/// and the next one, whose timestamp it needs, and the decoder holds one more while it waits: at
/// most five frames, 125 MB at 3840 by 2160 in 4:2:0, at 16 bits per sample.
/// `docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md` records
/// the decoding thread.
const FRAMES_AHEAD: usize = 8;

/// How the decoder reads the file, the same in both passes.
fn decoder_options() -> Options {
    Options::default()
}

/// Checks the file and gives exit code 0 or 1, or why there is no verdict.
fn check(check: &Check) -> Result<u8, NoVerdict> {
    refuse_clashing_report_paths(check)?;
    let input = input_file(&check.file)?;
    let decode_threads = if check.time_range.is_none() && check.threads.get() >= 4 {
        (check.threads.get() / 4).clamp(2, 4)
    } else {
        1
    };
    let mut warned_memory = false;
    check_using(check, &input, true, decode_threads, &mut warned_memory)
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
) -> Result<u8, NoVerdict> {
    let path = &check.file;
    let mut options = decoder_options();
    options.decode_threads = decode_threads;
    let mut video = match PresentedVideo::open_with(path, &options, Presentation::StoredPictures) {
        Ok(video) => video,
        Err(_) if decode_threads > 1 => {
            return check_using(check, input, parallel, 1, warned_memory);
        }
        Err(error) => return Err(NoVerdict::file(path, error)),
    };
    let info = video.info().clone();
    // Without this, a verdict could rest on a picture that a player crops before showing it.
    if let Some(refusal) = decoder::container_crop_refusal(&info) {
        return Err(NoVerdict::file(path, refusal));
    }
    // Without this, a verdict could rest on a picture that a player turns, stretches or slants
    // in a way the analysis cannot follow. Why:
    // docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md.
    if let Some(refusal) = decoder::turn_refusal(&info) {
        return Err(NoVerdict::file(path, refusal));
    }
    // Without this, a picture too large for the machine ends the run with the system's kill or
    // an aborted allocation, and no message that says why.
    let frames_fit = memory_fit(check, &info, 1);
    match &frames_fit {
        memory::Fit::Enough => {}
        memory::Fit::Perhaps(warning) => {
            if !*warned_memory {
                warn_of_memory(path, warning);
                *warned_memory = true;
            }
        }
        memory::Fit::Short(refusal) => return Err(NoVerdict::file(path, refusal)),
    }
    let first = match video.next() {
        Some(Ok(frame)) => frame,
        Some(Err(_)) | None if decode_threads > 1 => {
            drop(video);
            return check_using(check, input, parallel, 1, warned_memory);
        }
        None => return Err(NoVerdict::file(path, "the file has no frames")),
        Some(Err(error)) => return Err(NoVerdict::file(path, error)),
    };
    // An animated image is read as a loop, so its frame count is not the count analysed.
    let mut progress = Progress::new(
        &input.name,
        info.frame_count.filter(|_| !info.animated_image),
    );
    let (mut analyzer, mut pictures) = analyzer_for(check, *first.format(), &info, parallel)
        .map_err(|error| NoVerdict::file(path, error))?;
    let limited = check
        .time_range
        .map(|range| {
            time_range::limit(&mut analyzer, range, &check.rule_sets)
                .map(|margins| (range, margins))
        })
        .transpose()
        .map_err(NoVerdict::run)?;
    let read = match decode(
        video,
        first,
        &mut analyzer,
        &mut progress,
        path,
        &mut pictures,
    ) {
        Ok(read) => read,
        Err(_) if decode_threads > 1 => {
            drop(analyzer);
            drop(pictures);
            return check_using(check, input, parallel, 1, warned_memory);
        }
        Err(error) => return Err(error),
    };
    if !analyzer.resolved() {
        drop(analyzer);
        drop(pictures);
        return check_using(check, input, false, decode_threads, warned_memory);
    }
    if let Some(error) = read.refused {
        if decode_threads > 1 {
            drop(analyzer);
            drop(pictures);
            return check_using(check, input, parallel, 1, warned_memory);
        }
        return Err(NoVerdict::file(path, error));
    }
    if read.offers_one_frame {
        return Err(NoVerdict::still(path));
    }
    let (file_read, notes) = (read.decoded, read.notes);
    let end = file_read.end;
    if let (Some((range, _)), Some(end)) = (limited, end)
        && let Some(beyond) = time_range::beyond_the_file(range, end)
    {
        return Err(NoVerdict::file(path, beyond));
    }
    analyzer.replay_recent(file_read.last_frame_ends, |position, frame| {
        pictures.capture(position, frame);
    });
    analyzer.allow_retry();
    let replay_handled_parallel = if check.threads.get() >= 8 {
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
        }
        impl Drop for AsyncStretchReader {
            fn drop(&mut self) {
                self.req_tx = None;
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
            }
        }
        let workers = (check.threads.get() / 6).clamp(2, 4);
        let mut worker_options = options.clone();
        worker_options.decode_threads = 2.min(options.decode_threads.max(1));
        analyzer.replay_parallel(
            file_read.last_frame_ends,
            workers,
            || {
                let (req_tx, req_rx) = mpsc::channel::<StretchReq>();
                let r_path = path.clone();
                let r_opts = worker_options.clone();
                let handle = thread::spawn(move || {
                    const SEEK_THRESHOLD: u64 = 250;
                    let mut video =
                        PresentedVideo::open_with(&r_path, &r_opts, Presentation::StoredPictures)
                            .ok();
                    let mut position = 0_u64;
                    let mut can_seek = true;
                    for (first, last, first_ts, needed, frame_tx) in req_rx {
                        if video.is_none() {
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
                }
            },
            |reader, first, last, first_ts, need_frame, emit| {
                let Some(req_tx) = reader.req_tx.as_ref() else {
                    return;
                };
                let needed: Vec<bool> = (first..=last).map(need_frame).collect();
                let (frame_tx, frame_rx) = mpsc::sync_channel(FRAMES_AHEAD);
                if req_tx
                    .send((first, last, first_ts, needed, frame_tx))
                    .is_err()
                {
                    return;
                }
                for (pos, frame) in frame_rx {
                    if !emit(pos, frame) {
                        break;
                    }
                }
            },
        )
    } else {
        false
    };
    if !replay_handled_parallel {
        let stretches = analyzer.replay_stretches(file_read.last_frame_ends);
        if !stretches.is_empty() {
            replay(path, &options, &stretches, &mut analyzer, &mut pictures);
            loop {
                let retry = analyzer.retry_stretches();
                if retry.is_empty() {
                    break;
                }
                replay(path, &options, &retry, &mut analyzer, &mut pictures);
            }
        }
    }
    let Some(analysis) = file_read
        .finish(analyzer)
        .map_err(|error| NoVerdict::file(path, error))?
    else {
        drop(pictures);
        return check_using(check, input, false, decode_threads, warned_memory);
    };
    let decided = decoder::interpretations(&info, &notes, &options, file_read.clock);
    let range_end = check.time_range.and_then(TimeRange::to);
    let frame_entries = mapping::entries(&analysis, file_read.clock, &decided, range_end)
        .map_err(NoVerdict::run)?;
    // Why an interlaced file is measured twice:
    // docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md.
    let fields = if decoder::has_interlaced_frames(&info, &notes) {
        measure_fields(check, path, &options, &info, &input.name, &frames_fit)?
    } else {
        FieldMeasurement::NotInterlaced
    };
    let field_entries = match &fields {
        FieldMeasurement::Measured(fields) => Some(
            mapping::entries(
                &fields.analysis,
                fields.decoded.clock,
                &decoder::interpretations(&info, &fields.notes, &options, fields.decoded.clock),
                range_end,
            )
            .map_err(NoVerdict::run)?,
        ),
        FieldMeasurement::NotInterlaced | FieldMeasurement::NotMeasured(_) => None,
    };
    let entries = match &field_entries {
        Some(field_entries) => both_ways(&frame_entries, field_entries)?,
        None => frame_entries.clone(),
    };
    let viewing_condition =
        mapping::viewing_condition(analysis.viewing_condition, &analysis.format)
            .map_err(NoVerdict::run)?;
    let duration = end.map(|end| report::Time::new(end.numerator(), end.denominator()));
    let video = mapping::video(&analysis.format, duration, &notes, file_read.clock)
        .map_err(NoVerdict::run)?;
    let empty_frame_slots = video.empty_frame_slots;
    let unstated_length = video.unstated_length;
    let unchecked = match &fields {
        FieldMeasurement::Measured(fields) if fields.stopped.is_none() => {
            not_checked(false).into_iter().map(str::to_owned).collect()
        }
        _ => unchecked(&info, &notes),
    };
    let inconsistent = |error| NoVerdict::run(format!("the report is inconsistent: {error}"));
    let results = entries.iter().map(|entry| entry.result.clone()).collect();
    let tool_version = env!("CARGO_PKG_VERSION");
    let mut report = match (&fields, &field_entries) {
        (FieldMeasurement::Measured(fields), Some(field_entries)) => Report::measured_both_ways(
            tool_version,
            input.clone(),
            video,
            viewing_condition.clone(),
            unchecked.clone(),
            results,
            crate::presentation::report(
                fields.state,
                fields.stopped.clone(),
                field_entries,
                &frame_entries,
                fields.decoded.clock,
                &fields.notes,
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
    let stated = limited.map(|(range, margins)| file_read.stated(range, margins));
    if let Some(stated) = stated {
        report = report.of_time_range(stated).map_err(inconsistent)?;
    }

    let mut outputs: Vec<(PathBuf, String)> = Vec::new();
    let mut json_to_standard_output = None;
    match &check.json {
        Some(Destination::StandardOutput) => json_to_standard_output = Some(report.to_json()),
        Some(Destination::File(json)) => outputs.push((json.clone(), report.to_json())),
        None => {}
    }
    // The automatic report comes with the summary, whose last line says where it is. A run whose
    // standard output is the JSON report writes no file it was not asked for.
    let automatic = check.html == Html::Automatic && json_to_standard_output.is_none();
    let mut automatic_page = None;
    let mut verified_unchanged = false;
    if check.html.path().is_some() || automatic {
        progress.step("reading the still frames");
        let wanted =
            wanted_stills(&frame_entries, None, file_read.clock).map_err(NoVerdict::run)?;
        let mut stills = stills::read_with_cache(
            path,
            &options,
            Presentation::StoredPictures,
            None,
            &wanted,
            pictures,
        )?;
        if let (FieldMeasurement::Measured(fields), Some(field_entries)) = (&fields, &field_entries)
        {
            let wanted = wanted_stills(field_entries, Some(&frame_entries), fields.decoded.clock)
                .map_err(NoVerdict::run)?;
            stills.extend(stills::read(
                path,
                &options,
                Presentation::SpatialBobRepeat,
                Some(fields.state),
                &wanted,
            )?);
        }
        // All reads of the input file are complete; verify unchanged bytes concurrently
        // with HTML PNG encoding and rendering.
        let (page, unchanged_result) = thread::scope(|scope| {
            let verify = scope.spawn(|| unchanged(path, input));
            let page = report.to_html_with_threads(stills, check.threads);
            let unchanged_result = verify
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            (page, unchanged_result)
        });
        unchanged_result?;
        verified_unchanged = true;
        let page = page
            .map_err(|error| NoVerdict::run(format!("the HTML report can't be built: {error}")))?;
        match check.html.path() {
            Some(html) => outputs.push((html.clone(), page)),
            None => automatic_page = Some(page),
        }
    }
    if !verified_unchanged {
        unchanged(path, input)?;
    }
    progress.clear();
    let exit_code = if entries
        .iter()
        .any(|entry| entry.result.verdict == Verdict::Fail)
    {
        EXIT_FAIL
    } else {
        EXIT_PASS
    };
    let automatic = automatic_page.map(|page| Automatic {
        name: automatic_name(path),
        page,
        input: path,
    });
    write_everything(
        &outputs,
        automatic,
        |automatic| match json_to_standard_output {
            Some(json) => json,
            None => summary::text(
                &entries,
                &summary::Context {
                    exit_code,
                    viewing_condition: &viewing_condition,
                    notices: notices(&info, empty_frame_slots, unstated_length)
                        .into_iter()
                        .chain(fields.notices())
                        .collect(),
                    not_checked: &unchecked,
                    time_range: stated,
                    full_report: match (&check.html, automatic) {
                        (Html::At(html), _) => summary::FullReport::At(html.display().to_string()),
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
        },
        check.colour,
    )?;
    Ok(exit_code)
}

/// The name of the automatic HTML report of `file`: its own name with `.seizurecheck.html` added,
/// so the reports of several videos in one directory do not replace each other.
fn automatic_name(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or(file.as_os_str()).to_os_string();
    name.push(".seizurecheck.html");
    PathBuf::from(name)
}

/// The HTML report a run writes without being asked.
struct Automatic<'a> {
    /// The report's file name, placed in the working directory or the one for temporary files.
    name: PathBuf,
    page: String,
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
fn analyzer_for(
    check: &Check,
    format: seizurecheck_core::frame::FrameFormat,
    info: &VideoInfo,
    parallel: bool,
) -> Result<(ParallelAnalyzer, stills::Pictures), AnalysisError> {
    let bytes = check.memory.or_else(memory::available).unwrap_or(0);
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
    let mut spare = if parallel {
        bytes.saturating_sub(reserve)
    } else {
        0
    };
    let target_pattern_workers = if check.threads.get() >= 16 {
        (check.threads.get() / 2).min(12)
    } else if check.threads.get() >= 8 {
        (check.threads.get() / 2).min(6)
    } else {
        1
    };
    let default_pattern_workers =
        target_pattern_workers.min(check.rule_sets.len().saturating_mul(2));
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
    let recent_budget =
        if parallel && has_patterns && check.rule_sets.len() >= 6 && check.threads.get() >= 12 {
            usize::try_from(pixels.saturating_mul(6 * 11 * 48)).ok()
        } else if parallel && has_patterns && check.threads.get() >= 8 && spare > 0 {
            let half_spare = (spare / 2).min(pixels.saturating_mul(6 * 512));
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
    ParallelAnalyzer::new(
        &check.rule_sets,
        check.viewing_condition,
        format,
        check.threads,
        parallel,
        image_bytes,
    )
    .map(|mut analyzer| {
        if parallel && has_patterns && granted_pattern_workers > default_pattern_workers {
            analyzer.set_pattern_workers(granted_pattern_workers);
        }
        if let Some(budget) = recent_budget
            && budget > 0
        {
            analyzer.keep_recent(budget);
        }
        (analyzer, stills::Pictures::new(image_bytes))
    })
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

fn memory_fit(check: &Check, info: &VideoInfo, rate_factor: u64) -> memory::Fit {
    let Some(allowed) = check
        .memory
        .map(memory::Allowed::Stated)
        .or_else(|| memory::available().map(memory::Allowed::Available))
    else {
        return memory::Fit::Enough;
    };
    memory::fit(
        info.format.width,
        info.format.height,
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
    analysis: Analysis,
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

/// Measures the fields of the interlaced file `path`, each shown on its own as the
/// spatial-bob-repeat model reconstructs it, over the time range of `check`. A file the model
/// does not admit from its first pictures on is not measured, and the result says why. Where the
/// model stops later, the fields before that point keep what they found.
fn measure_fields(
    check: &Check,
    path: &Path,
    options: &Options,
    info: &VideoInfo,
    name: &str,
    frames_fit: &memory::Fit,
) -> Result<FieldMeasurement, NoVerdict> {
    let mut video = PresentedVideo::open_with(path, options, Presentation::SpatialBobRepeat)
        .map_err(|error| NoVerdict::file(path, error))?;
    let first = match video.next() {
        Some(Ok(first)) => first,
        Some(Err(error)) if !model_refusal(&error) => return Err(NoVerdict::file(path, error)),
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
    let fields_fit = memory_fit(check, info, 2);
    if let memory::Fit::Short(short) = fields_fit {
        return Ok(FieldMeasurement::NotMeasured(short));
    }
    if let Some(warning) = field_memory_warning(frames_fit, &fields_fit) {
        warn_of_memory(path, warning);
    }
    let mut progress = Progress::new(
        &format!("the fields of {name}"),
        info.frame_count
            .filter(|_| !info.animated_image)
            .map(|frames| frames.saturating_mul(2)),
    );
    let (mut analyzer, mut pictures) = analyzer_for(check, *first.format(), info, false)
        .map_err(|error| NoVerdict::file(path, error))?;
    if let Some(range) = check.time_range {
        time_range::limit(&mut analyzer, range, &check.rule_sets).map_err(NoVerdict::run)?;
    }
    let read = decode(
        video,
        first,
        &mut analyzer,
        &mut progress,
        path,
        &mut pictures,
    )?;
    progress.clear();
    let Some(state) = read.presentation else {
        return Err(NoVerdict::run(
            "the field model measured the fields without saying how",
        ));
    };
    if read.offers_one_frame {
        return Ok(FieldMeasurement::NotMeasured(
            "the field model gave one picture only".to_owned(),
        ));
    }
    let stopped = match (read.refused, read.decoded.end) {
        (None, _) => None,
        (Some(error), _) if !model_refusal(&error) => return Err(NoVerdict::file(path, error)),
        (Some(error), Some(end)) => Some(report::FieldsStopped {
            at: report::Time::new(end.numerator(), end.denominator()),
            reason: refusal_words(&error),
        }),
        (Some(_), None) => {
            return Err(NoVerdict::run(
                "the field model stopped without an end to its fields",
            ));
        }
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
        (Err(error), _) => return Err(NoVerdict::file(path, error)),
    };
    Ok(FieldMeasurement::Measured(Box::new(Fields {
        analysis,
        decoded: read.decoded,
        notes: read.notes,
        state,
        stopped,
    })))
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
        return Err(NoVerdict::run(
            "the frames and the fields were measured against other rule sets",
        ));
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
/// analysis's detailed pattern replay. A frame that can't be read ends the replay, and the
/// analysis then asks for the whole file in full detail.
fn replay(
    path: &Path,
    options: &Options,
    stretches: &[(u64, u64)],
    analyzer: &mut ParallelAnalyzer,
    pictures: &mut stills::Pictures,
) {
    let Some(&(_, last)) = stretches.last() else {
        return;
    };
    let timestamps = analyzer.replay_stretch_timestamps(stretches);
    let Ok(mut video) = PresentedVideo::open_with(path, options, Presentation::StoredPictures)
    else {
        return;
    };
    let replay_path = path.to_path_buf();
    let replay_options = options.clone();
    thread::scope(|scope| {
        let (sender, frames) = mpsc::sync_channel(FRAMES_AHEAD);
        let reading = scope.spawn(move || {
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
                            return;
                        };
                        video = fresh;
                        position = 0;
                    }
                }
                while position < first {
                    if !video.skip_replay_picture() {
                        return;
                    }
                    position += 1;
                }
                if let Some(frame) = sought_frame {
                    if sender.send((position, frame)).is_err() {
                        return;
                    }
                    position += 1;
                }
                while position <= end {
                    let Some(Ok(frame)) = video.next() else {
                        return;
                    };
                    if sender.send((position, frame)).is_err() {
                        return;
                    }
                    position += 1;
                }
            }
        });
        // The next frame settles the preceding one. At end of file the
        // final call also measures the last picture itself.
        let mut previous = None;
        for (position, frame) in frames {
            analyzer.replay(position, &frame);
            if analyzer.replay_needs_retry() {
                break;
            }
            if let Some((index, before)) = previous.take()
                && analyzer.pattern_started_at(index)
            {
                pictures.capture(index, &before);
            }
            if position == last && analyzer.pattern_started_at(position) {
                pictures.capture(position, &frame);
            }
            previous = Some((position, frame));
        }
        reading
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    });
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
    /// range runs to the end of the file, which decoding then reached.
    fn stated(&self, range: TimeRange, margins: Margins) -> report::TimeRange {
        time_range::stated(
            range,
            margins,
            self.read_from,
            self.end.unwrap_or(Seconds::ZERO),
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
    progress: &mut Progress,
    path: &Path,
    pictures: &mut stills::Pictures,
) -> Result<Read, NoVerdict> {
    let mut notes_so_far = Notes::default();
    let mut presentation = video.state();
    let plane_pool = PlanePool::new();
    video.set_plane_pool(plane_pool.clone());
    analyzer.set_plane_pool(plane_pool);
    let (offered, decoding) = thread::scope(|scope| {
        let (sender, decoded) = mpsc::sync_channel(FRAMES_AHEAD);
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
            .feed_with_pictures(
                |worker| offer(frames, worker, progress, path),
                |position, frame| pictures.capture(position, frame),
            )
            .map_err(|error| NoVerdict::file(path, error))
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
        decoded: offers.decoded(video.end())?,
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
    /// What decoding gave, for a file whose decoder says it ends at `stated_end`, if it says.
    fn decoded(&self, stated_end: Option<Timestamp>) -> Result<Decoded, NoVerdict> {
        let clock = Clock { first: self.first };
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
    progress: &mut Progress,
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
        let offered = worker(frame, next).map_err(|error| NoVerdict::file(path, error))?;
        if offered == Offered::Ended {
            stopped = true;
            break;
        }
        if offered == Offered::Analysed {
            first_read.get_or_insert(timestamp);
        }
        last = Some(timestamp);
        frames_offered += 1;
        progress.analysed(frames_offered);
    }
    let (Some(first), Some(last)) = (first, last) else {
        return Err(NoVerdict::file(path, "the file has no frames"));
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

/// Reads the file again and gives no verdict when its bytes are no longer the ones the
/// fingerprint was taken of: the analysis or the still frames may then have read another file.
fn unchanged(path: &Path, input: &InputFile) -> Result<(), NoVerdict> {
    let again = input_file(path)?;
    if again.size_bytes == input.size_bytes && again.sha3_256 == input.sha3_256 {
        Ok(())
    } else {
        Err(NoVerdict::file(
            path,
            "the file changed while seizurecheck read it",
        ))
    }
}

fn open_input_file(path: &Path) -> Result<(String, File), NoVerdict> {
    let name = path
        .file_name()
        .ok_or_else(|| NoVerdict::file(path, "the path names no file"))?
        .to_string_lossy()
        .into_owned();
    let file = File::open(path).map_err(|error| NoVerdict::file(path, error))?;
    Ok((name, file))
}

fn hash_open_file(path: &Path, name: String, mut file: File) -> Result<InputFile, NoVerdict> {
    let mut hasher = Sha3_256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut size: u64 = 0;
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(NoVerdict::file(path, error)),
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

/// The first frame of every failure of the report, outlined where its window, its flash area or
/// its pattern is.
/// The still frames of the failures of `entries`. Failures found in the fields follow those
/// `frames_before` found in the frames in each rule set's list.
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
            wanted.push(Wanted {
                rule_set: entry.result.id.clone(),
                failure: offset + index,
                frame: still.frame,
                time: clock.time(still.frame.timestamp)?,
                outline: still.outline,
            });
        }
    }
    Ok(wanted)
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
    files: &[(PathBuf, String)],
    automatic: Option<Automatic<'_>>,
    standard_output: impl FnOnce(Option<AutomaticPlaced>) -> String,
    colour: anstream::ColorChoice,
) -> Result<(), NoVerdict> {
    let mut placed: Vec<(PathBuf, File)> = Vec::new();
    let result = (|| {
        // A side file that is not moved into place is removed when it is dropped.
        let mut beside = Vec::new();
        for (path, content) in files {
            beside.push(written_beside(path, content)?);
        }
        for ((path, _), file) in files.iter().zip(beside) {
            if names_a_placed_report(path, &placed).map_err(|error| cannot_write(path, &error))? {
                return Err(reports_in_one_file(path));
            }
            let report = file
                .persist(path)
                .map_err(|error| cannot_write(path, &error.error))?;
            placed.push((path.clone(), report));
        }
        let automatic = automatic.map(|automatic| place_automatic(&automatic, &mut placed));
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
        out.write_all(text.as_bytes())
            .and_then(|()| out.flush())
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
    automatic: &Automatic<'_>,
    placed: &mut Vec<(PathBuf, File)>,
) -> AutomaticPlaced {
    let mut reasons = Vec::new();
    // The temporary directory is often shared, and the report shows stills of the video, so
    // there it is readable by its owner alone.
    for (path, private) in [
        (automatic.name.clone(), false),
        (std::env::temp_dir().join(&automatic.name), true),
    ] {
        match place_one(&path, private, automatic, placed) {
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
    automatic: &Automatic<'_>,
    placed: &[(PathBuf, File)],
) -> Result<File, String> {
    if same_file(path, automatic.input)
        || names_a_placed_report(path, placed).map_err(|error| reason(path, &error))?
    {
        return Err(format!(
            "{}: names the file checked or another report",
            path.display()
        ));
    }
    side_file(path, &automatic.page, private)
        .map_err(|error| reason(path, &error))?
        .persist(path)
        .map_err(|error| reason(path, &error.error))
}

fn reason(path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", path.display())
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

/// The side file of [`written_beside`], for a `path` that names a file. A `private` one is
/// readable by its owner alone.
fn side_file(path: &Path, content: &str, private: bool) -> io::Result<NamedTempFile> {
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
    let mut file = builder.tempfile_in(directory_of(path))?;
    file.write_all(content.as_bytes())?;
    Ok(file)
}

fn cannot_write(path: &Path, error: &io::Error) -> NoVerdict {
    NoVerdict::run(format!(
        "cannot write the report {}: {error}",
        path.display()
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
            ("wcag-2-3-1", 160_029_312, 320_165_120, false),
            ("trace-2024", 160_021_632, 320_149_760, false),
            ("iso-9241-391", 160_063_232, 320_232_960, true),
            ("itu-r-bt1702-3", 160_054_272, 320_215_040, true),
            ("ofcom-annex-1", 160_067_712, 320_241_920, true),
            ("nhk-jba-2020", 160_064_512, 320_235_520, true),
        ];
        assert_eq!(cases.len(), crate::mapping::offered_rule_sets().len());
        for (id, estimate, reserve, eligible) in cases {
            let args = ["--standard", id, "--threads", "4", "--to", "1", "video"].map(Into::into);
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

    use super::{field_memory_warning, input_file, same_file, unchanged};
    #[cfg(unix)]
    use super::{names_a_placed_report, write_everything};
    use crate::memory::Fit;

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
            &[
                (json.clone(), "{}".to_owned()),
                (html.clone(), "<html>".to_owned()),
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
}
