//! Checks files through the library, as a front end does, and compares the results with the command's.

mod support;

use std::fs;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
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
    stdout, write_apng,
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

/// A front end shows times and measured numbers without reading the JSON report.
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
        "the rule set WCAG 2.3.1 is selected more than once. Nothing was checked. \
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
        "wcag-2-3-1".as_ref(),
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

/// A front end has no options, so a message names the setting. The command's own words are in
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
            Panics::AtPass(at) => assert!(stage != at, "a mistake in the front end"),
            Panics::AtFrameOf(at) => self.started.store(stage == at, Ordering::Relaxed),
        }
    }

    fn frame(&self) {
        let started = self.started.load(Ordering::Relaxed);
        assert!(!started, "a mistake in the front end");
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
        Some(&"a mistake in the front end"),
        "the panic's own words"
    );
}

#[test]
fn a_panic_of_the_progress_reaches_the_caller() {
    let path = flashing(&scratch("library-broken-progress"));

    assert_panic_reaches_the_caller(path, Panics::AtFrameOf("analysing"));
}

/// The grey frames are all the same, so the replay has to read from the first frame through the
/// second burst of stripes in one stretch. The gap between the bursts is longer than the 200 frames
/// from which a worker tries to skip it. That worker calls the progress while the other one waits.
#[test]
fn a_panic_of_the_progress_in_the_replay_reaches_the_caller() {
    let path = scratch("library-broken-progress-in-the-replay").join("stripes.apng");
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
            _ => &still,
        })
        .collect();
    write_apng(&path, 24, pictures.into_iter());

    let replay = "parallel replay including retries";
    assert_panic_reaches_the_caller(path.clone(), Panics::AtPass(replay));
    assert_panic_reaches_the_caller(path, Panics::AtFrameOf(replay));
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
