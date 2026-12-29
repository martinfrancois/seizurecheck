//! Checks files through the library that the command calls, and compares the results with the command's.

mod support;

use std::fs;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use seizurecheck::report::{Failure, Sha3Digest};
use seizurecheck::{
    CheckOptions, Distance, Length, NoVerdict, Progress, RequestedRange, RuleSetId, Screen,
    Verdict, ViewingCondition, check, check_with,
};
use sha3::{Digest as _, Sha3_256};
use support::{
    BLACK, GREY, Picture, WHITE, alternating, fixture, scratch, seizurecheck_as_given, stderr,
    stdout, write_apng, write_two_bursts_of_stripes,
};

/// The reason `file` gets no verdict, which must be the one the command prints.
fn refusal(file: &Path) -> String {
    let error = check(file, &CheckOptions::default()).expect_err("no verdict");
    assert!(error.refuses_the_file(), "{error}");
    let output = seizurecheck_as_given(["--no-html".as_ref(), file.as_os_str()]);
    assert_eq!(error.exit_code(), 2);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stderr(&output), format!("seizurecheck: {error}\n"));
    error.to_string()
}

/// The words of an error that says nothing about the file.
fn unfinished(error: &NoVerdict) -> String {
    assert!(!error.refuses_the_file(), "{error}");
    assert_eq!(error.exit_code(), 3);
    error.to_string()
}

fn flashing(directory: &Path) -> std::path::PathBuf {
    let path = directory.join("flashing.apng");
    let black = Picture::filled(64, 36, BLACK);
    let white = Picture::filled(64, 36, WHITE);
    write_apng(&path, 20, alternating(&black, &white, 20).iter());
    path
}

#[test]
fn a_container_crop_gets_the_refusal_of_the_command() {
    let refusal = refusal(&fixture("container-crop-around-a-flash.mkv"));

    assert!(
        refusal.contains("the container asks a player to crop the picture"),
        "{refusal}"
    );
}

#[test]
fn a_still_image_gets_the_refusal_of_the_command() {
    let path = scratch("library-still-image").join("still.apng");
    write_apng(&path, 20, [Picture::filled(64, 36, GREY)].iter());

    let refusal = refusal(&path);

    assert!(
        refusal.contains("a still image gets no verdict"),
        "{refusal}"
    );
}

#[test]
fn a_check_gives_the_report_of_the_command() {
    let path = flashing(&scratch("library-report"));

    let checked = check(&path, &CheckOptions::default()).expect("a verdict");

    let output = seizurecheck_as_given([path.as_os_str(), "--json".as_ref(), "-".as_ref()]);
    assert_eq!(output.status.code(), Some(i32::from(checked.exit_code())));
    assert_eq!(checked.report.to_json(), stdout(&output));
    assert_eq!(checked.exit_code(), 1);
    assert_eq!(checked.report.rule_sets().len(), 6);
    assert!(
        checked
            .report
            .rule_sets()
            .iter()
            .all(|rule_set| rule_set.verdict == Verdict::Fail)
    );
    let mut html = Vec::new();
    checked.html().expect("a consistent report")(&mut html).expect("written to memory");
    let html = String::from_utf8(html).expect("UTF-8");
    assert!(html.contains("data:image/png;base64,"), "no still frame");
}

/// The report gives times and measured numbers, which are those of its JSON form.
#[test]
fn a_caller_reads_the_numbers_of_the_json_report() {
    let path = fixture("timecode-10h-flash.mov");

    let report = check(&path, &CheckOptions::default())
        .expect("a verdict")
        .report;

    let json: serde_json::Value = serde_json::from_str(&report.to_json()).expect("valid JSON");
    let rate = report.video().frame_rate.expect("a frame rate");
    let rate_of_json = &json["video"]["frame_rate"];
    assert_eq!(
        rate_of_json["frames_per_second"].as_f64(),
        Some(rate.frames_per_second())
    );
    assert_eq!(rate_of_json["numerator"], rate.numerator());
    assert_eq!(rate_of_json["denominator"], rate.denominator());
    let failure: &Failure = &report.rule_sets()[0].failures[0];
    let failure_of_json = &json["rule_sets"][0]["failures"][0];
    assert_eq!(
        failure_of_json["start"]["seconds"].as_f64(),
        Some(failure.start.seconds())
    );
    let measurement = &failure.measurements[0];
    let measurement_of_json = &failure_of_json["measurements"][0];
    assert_eq!(
        measurement_of_json["measured"].as_f64(),
        Some(measurement.measured.value())
    );
    assert_eq!(
        measurement_of_json["limit"].as_f64(),
        Some(measurement.limit.value())
    );
}

#[test]
fn a_check_without_flash_maps_leaves_them_out_of_the_report_alone() {
    let path = flashing(&scratch("library-flash-maps"));
    let with = check(&path, &CheckOptions::default()).expect("a verdict");
    let mut options = CheckOptions::default();
    options.flash_maps = false;

    let without = check(&path, &options).expect("a verdict");

    for (with, without) in with
        .report
        .rule_sets()
        .iter()
        .zip(without.report.rule_sets())
    {
        assert!(with.flash_map.is_some(), "{}", with.id);
        assert!(without.flash_map.is_none(), "{}", without.id);
        assert_eq!(with.failures, without.failures);
    }
}

#[test]
fn a_video_whose_picture_grows_gets_the_report_of_the_command() {
    // The decoder ends at each larger picture, and the check starts again at the largest one.
    let path = fixture("vp8-picture-grows-twice.webm");

    let checked = check(&path, &CheckOptions::default()).expect("a verdict");

    let output = seizurecheck_as_given([path.as_os_str(), "--json".as_ref(), "-".as_ref()]);
    assert_eq!(output.status.code(), Some(i32::from(checked.exit_code())));
    let report = checked.report.to_json();
    assert_eq!(report, stdout(&output));
    assert!(report.contains("pictures-of-another-size-enlarged"));
}

#[test]
fn a_selection_without_a_rule_set_or_with_one_twice_gets_no_verdict() {
    let path = flashing(&scratch("library-selection"));
    let reason = |rule_sets| {
        let mut options = CheckOptions::default();
        options.rule_sets = rule_sets;
        unfinished(&check(&path, &options).expect_err("no verdict"))
    };

    assert_eq!(
        reason(Vec::new()),
        "no rule set is selected. Nothing was checked. There is no verdict."
    );
    assert_eq!(
        reason(vec![RuleSetId::Wcag2_3_1; 2]),
        "the rule set WCAG 2.2 SC 2.3.1 is selected more than once. Nothing was checked. \
         There is no verdict."
    );
}

#[test]
fn a_time_range_gives_the_report_of_the_command() {
    let path = flashing(&scratch("library-time-range"));
    let mut options = CheckOptions::default();
    options.time_range = RequestedRange::between(Some("0.1"), Some("0:00.8")).expect("a range");

    let checked = check(&path, &options).expect("a verdict");

    let output = seizurecheck_as_given([
        path.as_os_str(),
        "--from".as_ref(),
        "0.1".as_ref(),
        "--to".as_ref(),
        "0:00.8".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(checked.report.to_json(), stdout(&output));
    let refused = |from, to| unfinished(&RequestedRange::between(from, to).expect_err("no range"));
    assert!(refused(Some("noon"), None).contains("noon is not a time"));
    let reversed = refused(Some("2"), Some("1"));
    assert!(
        reversed.contains("the time range ends before it starts"),
        "{reversed}"
    );
}

#[test]
fn a_range_of_distances_gives_the_report_of_the_command() {
    let path = flashing(&scratch("library-distance-range"));
    let range = Distance::Range {
        nearest: Length::millimetres(450),
        farthest: Length::millimetres(650),
    };
    let mut options = CheckOptions::default();
    options.rule_sets = vec![RuleSetId::Wcag2_3_1];
    options.viewing_condition =
        ViewingCondition::stated(Screen::millimetres(480, 270), range).expect("a condition");

    let checked = check(&path, &options).expect("a verdict");

    let output = seizurecheck_as_given([
        path.as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--screen".as_ref(),
        "480x270mm".as_ref(),
        "--distance".as_ref(),
        "450mm..650mm".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    let json = checked.report.to_json();
    assert_eq!(json, stdout(&output));
    assert!(
        json.contains("\"farthest_viewing_distance_mm\": 650"),
        "{json}"
    );
}

/// The library knows no option, so a message names the setting. The command's own words are in
/// `cli.rs`.
#[test]
fn a_message_names_a_setting_and_no_option_of_the_command() {
    let path = flashing(&scratch("library-names-settings"));
    let reason = |set: fn(&mut CheckOptions)| {
        let mut options = CheckOptions::default();
        set(&mut options);
        unfinished(&check(&path, &options).expect_err("no verdict"))
    };

    let memory = reason(|options| options.memory = Some(1_000_000));
    let timecode = reason(|options| {
        options.time_range = RequestedRange::between(Some("10:00:00:00"), None).expect("a range");
    });

    assert!(
        memory.contains("the memory limit allows 0.0 GB"),
        "{memory}"
    );
    assert!(
        timecode.contains("a timecode needs a file that states the timecode of its first frame"),
        "{timecode}"
    );
    for words in [memory, timecode] {
        assert!(words.starts_with(&path.display().to_string()), "{words}");
        assert!(!words.contains("--"), "{words}");
    }
}

/// Writes other bytes into the file at one step of the check.
struct Meddler<'a> {
    file: &'a Path,
    at: &'static str,
    done: AtomicBool,
}

impl Progress for Meddler<'_> {
    fn step(&self, stage: &str, _: u64) {
        if stage == self.at {
            fs::write(self.file, b"another video").expect("written");
            self.done.store(true, Ordering::Relaxed);
        }
    }
}

/// Checks a file that gets other bytes at the step `at`, which must blame the change alone.
fn assert_changed(path: &Path, at: &'static str, mut options: CheckOptions) {
    options.pictures = false;
    let meddler = Meddler {
        file: path,
        at,
        done: AtomicBool::new(false),
    };

    let result = check_with(path, &options, &meddler, |checked| checked.exit_code());

    assert!(meddler.done.load(Ordering::Relaxed), "no step \"{at}\"");
    let error = unfinished(&result.expect_err("the file changed"));
    assert!(
        error.contains("the file changed while seizurecheck read it"),
        "{error}"
    );
}

#[test]
fn a_file_that_changes_during_the_check_gets_no_verdict() {
    let path = flashing(&scratch("library-changed-file"));

    assert_changed(&path, "finishing analysis", CheckOptions::default());
}

/// Zeros after the last chunk, which no reader of the picture looks at, make the file long enough for
/// its blocks to be hashed first and its fingerprint to be taken beside the analysis.
#[test]
fn a_long_file_that_changes_during_the_check_gets_no_verdict() {
    let path = flashing(&scratch("library-changed-long-file"));
    let length = 17 << 20;
    let file = fs::OpenOptions::new().write(true).open(&path);
    file.and_then(|file| file.set_len(length)).expect("longer");
    let mut options = CheckOptions::default();
    options.threads = NonZeroUsize::new(4).expect("positive");
    let checked = check(&path, &options).expect("a verdict");
    let bytes = fs::read(&path).expect("read");
    let digest = Sha3Digest(Sha3_256::digest(&bytes).into()).to_string();
    let json = checked.report.to_json();
    assert!(json.contains(&digest), "{digest} is not in {json}");
    assert!(json.contains(&length.to_string()), "{json}");

    assert_changed(&path, "finishing analysis", options);
}

#[test]
fn a_file_that_changes_before_it_is_refused_is_not_refused() {
    let path = scratch("library-changed-still").join("still.apng");
    write_apng(&path, 20, [Picture::filled(64, 36, GREY)].iter());

    assert_changed(
        &path,
        "checking that the file did not change",
        CheckOptions::default(),
    );
}

/// Where a progress panics.
#[derive(Clone, Copy)]
enum Panics {
    /// When this pass starts.
    AtPass(&'static str),
    /// At the first frame after this pass started.
    AtFrameOf(&'static str),
}

struct Broken {
    panics: Panics,
    started: AtomicBool,
}

impl Progress for Broken {
    fn pass(&self, stage: &str, _: Option<u64>, _: u64) {
        match self.panics {
            Panics::AtPass(at) => assert!(stage != at, "a mistake in the progress"),
            Panics::AtFrameOf(at) => self.started.store(stage == at, Ordering::Relaxed),
        }
    }

    fn frame(&self) {
        let started = self.started.load(Ordering::Relaxed);
        assert!(!started, "a mistake in the progress");
    }
}

/// Checks `path` on 8 threads with a progress that `panics`, and expects that panic.
/// The check runs on a thread of its own, so that one that waits for ever fails the test after two
/// minutes and can't hold up the test run.
fn assert_panic_reaches_the_caller(path: PathBuf, panics: Panics) {
    let mut options = CheckOptions::default();
    options.threads = NonZeroUsize::new(8).expect("8 threads");
    // With little free memory the check measures every frame in detail at once, and no replay
    // follows.
    options.memory = Some(1_000_000_000);
    let (sender, ended) = mpsc::channel();

    thread::spawn(move || {
        let progress = Broken {
            panics,
            started: AtomicBool::new(false),
        };
        let check = || check_with(&path, &options, &progress, |checked| checked.exit_code());
        let _ = sender.send(catch_unwind(AssertUnwindSafe(check)));
    });

    let panic = ended
        .recv_timeout(Duration::from_secs(120))
        .expect("the check waits for a thread that panicked")
        .expect_err("the panic must reach the caller");
    assert_eq!(
        panic.downcast_ref(),
        Some(&"a mistake in the progress"),
        "the panic's own words"
    );
}

#[test]
fn a_panic_of_the_progress_reaches_the_caller() {
    let path = flashing(&scratch("library-broken-progress"));

    assert_panic_reaches_the_caller(path, Panics::AtFrameOf("analysing"));
}

/// Writes a video whose two bursts of stripes are further apart than the analysis keeps frames, with
/// the pictures `first` ahead of them. The grey frames are all the same, so the replay has to read
/// through the second burst in one stretch. The gap between the bursts is longer than the 200 frames
/// from which a worker tries to skip it.
fn stripes_far_apart(path: &Path, first: &[Picture]) {
    let still = Picture::filled(128, 64, GREY);
    let stripes: Vec<Picture> = (0..6)
        .map(|step| {
            (0..18).fold(Picture::filled(128, 64, WHITE), |picture, stripe| {
                let left = (stripe * 8_u32).saturating_sub(step * 2);
                let right = (stripe * 8 + 4).saturating_sub(step * 2).min(128);
                picture.with_rectangle((left.min(right), 0, right - left.min(right), 64), BLACK)
            })
        })
        .collect();
    let pictures: Vec<&Picture> = (0..950)
        .map(|frame| match frame {
            300..355 | 875..930 => &stripes[frame % 6],
            _ => first.get(frame).unwrap_or(&still),
        })
        .collect();
    write_apng(path, 24, pictures.into_iter());
}

/// One worker calls the progress while the other one waits.
#[test]
fn a_panic_of_the_progress_in_the_replay_reaches_the_caller() {
    let path = scratch("library-broken-progress-in-the-replay").join("stripes.apng");
    write_two_bursts_of_stripes(&path);

    let replay = "parallel replay including retries";
    assert_panic_reaches_the_caller(path.clone(), Panics::AtPass(replay));
    assert_panic_reaches_the_caller(path, Panics::AtFrameOf(replay));
}

/// Whether the check wants freed memory given back at once now. Only the test below uses it.
static AT_ONCE: AtomicBool = AtomicBool::new(false);
/// How often the check has said so, either way.
static SAID: AtomicUsize = AtomicUsize::new(0);

fn give_back_at_once(at_once: bool) {
    AT_ONCE.store(at_once, Ordering::Relaxed);
    SAID.fetch_add(1, Ordering::Relaxed);
}

/// Notes each step and pass and whether memory goes back at once when it starts. Panics in the pass
/// `breaks`.
#[derive(Default)]
struct AtOnce {
    stages: Mutex<Vec<(String, bool)>>,
    breaks: Option<&'static str>,
}

impl Progress for AtOnce {
    fn step(&self, stage: &str, _: u64) {
        let mut stages = self.stages.lock().expect("no panic while it is held");
        stages.push((stage.to_owned(), AT_ONCE.load(Ordering::Relaxed)));
    }

    fn pass(&self, stage: &str, _: Option<u64>, _: u64) {
        self.step(stage, 0);
        assert_ne!(self.breaks, Some(stage), "the progress breaks");
    }
}

#[test]
fn only_a_first_pass_before_a_replay_lets_freed_memory_wait() {
    let path = scratch("library-freed-memory").join("stripes.apng");
    write_two_bursts_of_stripes(&path);
    let whole = RequestedRange::default();
    let from_the_start = RequestedRange::between(Some("0"), None).expect("a range");
    let (parallel, stretches) = ("parallel replay including retries", "detailed replay");

    // What chooses the pass by the memory: `the_memory_chooses_the_pass_over_a_small_clip` in run.rs.
    for (case, threads, memory, range, replay) in [
        (
            "full parallel pass",
            8,
            1_000_000_000,
            whole,
            Some(parallel),
        ),
        (
            "the same, one stretch after the other",
            4,
            1_000_000_000,
            whole,
            Some(stretches),
        ),
        ("small parallel pass", 8, 250_000_000, whole, Some(parallel)),
        ("one pass on one thread", 1, 1_000_000_000, whole, None),
        (
            "one pass over a time range",
            8,
            1_000_000_000,
            from_the_start,
            None,
        ),
    ] {
        let mut options = CheckOptions::default();
        options.threads = threads.try_into().expect("not 0");
        options.memory = Some(memory);
        options.time_range = range;
        SAID.store(0, Ordering::Relaxed);
        let without = check(&path, &options).expect("a verdict").report;
        assert_eq!(SAID.load(Ordering::Relaxed), 0, "{case}: nobody was asked");

        options.give_back_at_once = Some(give_back_at_once);
        let steps = AtOnce::default();
        let with = check_with(&path, &options, &steps, |checked| checked.report);

        assert_eq!(with.expect("a verdict"), without, "{case}");
        assert!(!AT_ONCE.load(Ordering::Relaxed), "{case}: at the end");
        let stages = steps.stages.into_inner().expect("no panic");
        let first = stages.iter().position(|(stage, _)| stage == "analysing");
        let (before, from_the_first_pass) = stages.split_at(first.expect("a first pass"));
        assert!(
            before.iter().all(|(_, at_once)| !at_once),
            "{case}: {before:?}"
        );
        let (first_pass, after) = from_the_first_pass.split_first().expect("it is there");
        assert_eq!(first_pass.1, replay.is_none(), "{case}: in the first pass");
        let analysis = after
            .iter()
            .take_while(|(stage, _)| stage != "building report");
        assert!(analysis.clone().count() > 1, "{case}: {after:?}");
        assert!(
            analysis.clone().all(|(_, at_once)| *at_once),
            "{case}: {after:?}"
        );
        let replayed = after
            .iter()
            .find(|(stage, _)| [parallel, stretches].contains(&&**stage));
        assert_eq!(replayed.map(|(stage, _)| &**stage), replay, "{case}");
    }

    // A check that ends early leaves nothing set either.
    for (threads, stage) in [(4, stretches), (1, "analysing")] {
        let mut options = CheckOptions::default();
        options.threads = threads.try_into().expect("not 0");
        options.memory = Some(1_000_000_000);
        options.give_back_at_once = Some(give_back_at_once);
        let breaks = AtOnce {
            breaks: Some(stage),
            ..AtOnce::default()
        };
        let broken = catch_unwind(AssertUnwindSafe(|| {
            check_with(&path, &options, &breaks, |_| ()).map_err(|error| error.to_string())
        }));
        assert!(broken.is_err(), "the panic in {stage} reaches the caller");
        let stages = breaks
            .stages
            .into_inner()
            .expect("no panic while it is held");
        assert_eq!(stages.last(), Some(&(stage.to_owned(), true)));
        assert!(!AT_ONCE.load(Ordering::Relaxed), "after a panic in {stage}");
    }
}

/// The frames read by a pass that counts the marked pixels after the analysis.
#[derive(Default)]
struct CountedAfterwards {
    counting: AtomicBool,
    frames: AtomicU64,
}

impl Progress for CountedAfterwards {
    fn pass(&self, stage: &str, _: Option<u64>, _: u64) {
        let counting = stage == "counting the marked pixels";
        self.counting.store(counting, Ordering::Relaxed);
    }

    fn frame(&self) {
        let counting = u64::from(self.counting.load(Ordering::Relaxed));
        self.frames.fetch_add(counting, Ordering::Relaxed);
    }
}

/// The JSON and HTML reports of the video at `path`, how many frames were counted for its marked pixels
/// before the report was written, and how many while it was.
fn both_reports(path: &Path, threads: usize, memory: u64) -> ((String, String), u64, u64) {
    let mut options = CheckOptions::default();
    options.threads = NonZeroUsize::new(threads).expect("at least one thread");
    options.memory = Some(memory);
    let (path, (sender, ended)) = (path.to_owned(), mpsc::channel());

    thread::spawn(move || {
        let counted = CountedAfterwards::default();
        let (reports, beside) = check_with(&path, &options, &counted, |checked| {
            let mut html = Vec::new();
            checked.html().expect("a report")(&mut html).expect("it is written");
            let html = String::from_utf8(html).expect("text");
            let reports = (checked.report.to_json(), html);
            (reports, checked.frames_counted_beside_the_report())
        })
        .expect("a verdict");
        let _ = sender.send((reports, counted.frames.into_inner(), beside));
    });

    ended
        .recv_timeout(Duration::from_secs(300))
        .expect("the check ends with a report")
}

/// The first 300 frames in grey with three flashes. They are so far apart that the frames before
/// each are counted on their own. All of them come before the stripes: a flash between the two bursts
/// would let the replay start there, and the frames from there on are few enough to be still in memory.
fn three_flashes() -> Vec<Picture> {
    let mut pictures = vec![Picture::filled(128, 64, GREY); 300];
    // Each of another size, so that a picture at the place of another one shows.
    for (at, width) in [(10, 128), (110, 112), (210, 96)] {
        let flash = [BLACK, WHITE]
            .map(|flash| Picture::filled(128, 64, GREY).with_rectangle((0, 0, width, 64), flash));
        for (index, picture) in pictures[at..at + 12].iter_mut().enumerate() {
            picture.clone_from(&flash[index % 2]);
        }
    }
    pictures
}

const ENOUGH: u64 = 4_000_000_000;

/// With 8 threads or more a part of the video is read again for its stripes. The count then starts when
/// a worker is done with that. On one thread it starts after the analysis, and the report is written
/// when it is over. On four it runs while the report is written.
#[test]
fn marked_pixels_counted_when_a_replay_worker_has_ended_give_the_same_report() {
    let path = scratch("library-marks-when-a-worker-has-ended").join("flashes-and-stripes.apng");
    stripes_far_apart(&path, &three_flashes());

    let (alone, before, beside) = both_reports(&path, 1, ENOUGH);
    let marked = alone.1.matches("in white: ").count();
    assert!(marked >= 3, "{marked} marked pictures");
    assert!(before > 0);
    assert_eq!(beside, 0);
    for (threads, memory) in [(4, ENOUGH), (8, ENOUGH), (24, ENOUGH), (8, 300_000_000)] {
        let (other, before, beside) = both_reports(&path, threads, memory);
        let run = format!("{threads} threads, {memory} bytes");
        assert!(alone == other, "{run}: another report");
        assert_eq!(before, 0, "{run}: the report waited for frames");
        assert_eq!(
            beside > 0,
            threads == 4,
            "{run}: {beside} frames afterwards"
        );
    }
}

#[test]
fn a_missing_file_is_not_refused() {
    let path = scratch("library-missing-file").join("missing.mp4");

    let error = check(&path, &CheckOptions::default()).expect_err("no file");

    let error = unfinished(&error);
    assert!(error.contains("the file does not exist"), "{error}");
}

/// Notes the name of each pass over the frames.
#[derive(Default)]
struct Passes(Mutex<Vec<String>>);

impl Progress for Passes {
    fn pass(&self, stage: &str, _: Option<u64>, _: u64) {
        let mut passes = self.0.lock().expect("no panic while it is held");
        passes.push(stage.to_owned());
    }
}

#[test]
fn the_last_frame_of_a_pattern_needs_no_second_reading() {
    let path = scratch("the_last_frame_of_a_pattern_needs_no_second_reading")
        .join("stripes-then-grey.apng");
    let mut stripes = Picture::filled(128, 64, BLACK);
    for (at, pixel) in stripes.rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        if at / 4 % 2 == 0 {
            *pixel = WHITE;
        }
    }
    let grey = Picture::filled(128, 64, GREY);
    let pictures = (0..80).map(|n| if n < 40 { &stripes } else { &grey });
    write_apng(&path, 20, pictures.collect::<Vec<_>>().into_iter());
    let mut options = CheckOptions::default();
    options.rule_sets = vec![RuleSetId::OfcomAnnex1];
    options.threads = 8.try_into().expect("not 0");
    let passes = Passes::default();

    let (times, html) = check_with(&path, &options, &passes, |checked| {
        let rule_sets = checked.report.rule_sets();
        let times: Vec<_> = rule_sets
            .iter()
            .flat_map(|rule_set| &rule_set.failures)
            .map(|failure| (failure.start.seconds(), failure.end.seconds()))
            .collect();
        let mut html = Vec::new();
        checked.html().expect("a report")(&mut html).expect("it is written");
        (times, String::from_utf8(html).expect("text"))
    })
    .expect("a verdict");

    assert!(
        times
            .iter()
            .any(|&(start, end)| start < end && (1.9..=2.0).contains(&end)),
        "the pattern fails until the stripes leave after 2 seconds: {times:?}"
    );
    assert!(html.contains("Last frame at"));
    let passes = passes.0.into_inner().expect("no panic while it was held");
    assert!(
        !passes.iter().any(|pass| pass.contains("stills")),
        "no frame is read again for a still: {passes:?}"
    );
}

/// Whether a check of `path` reads the file once more for the still frames of its failures.
fn reads_stills_again(path: &Path, rule_sets: &[RuleSetId], threads: usize) -> bool {
    let mut options = CheckOptions::default();
    options.rule_sets = rule_sets.to_vec();
    options.threads = NonZeroUsize::new(threads).expect("at least one thread");
    options.memory = Some(ENOUGH);
    let passes = Passes::default();

    let html = check_with(path, &options, &passes, |checked| {
        let mut html = Vec::new();
        checked.html().expect("a report")(&mut html).expect("it is written");
        String::from_utf8(html).expect("text")
    })
    .expect("a verdict");

    assert!(
        html.contains("First frame at"),
        "a failure has its still frames"
    );
    let passes = passes.0.into_inner().expect("no panic while it was held");
    passes.iter().any(|pass| pass == "reading missing stills")
}

/// Only a pass with pattern bounds keeps the frames of a flash failure. It needs four threads and a
/// rule for patterns.
#[test]
fn a_flash_failure_is_read_again_only_without_pattern_bounds() {
    let path = flashing(&scratch("library-flash-read-again"));
    let (wcag, ofcom) = (RuleSetId::Wcag2_3_1, RuleSetId::OfcomAnnex1);

    assert!(!reads_stills_again(&path, &[ofcom], 8));
    assert!(reads_stills_again(&path, &[ofcom], 3));
    assert!(reads_stills_again(&path, &[wcag], 8));
}
