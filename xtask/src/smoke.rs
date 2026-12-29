//! Runs a `seizurecheck` program on a video this task generates and compares its JSON report with a
//! pinned digest. The program of an archive also runs its self-test.
//!
//! The release workflow runs it on the program of every archive, on the platform the archive is
//! for, and `ci/check.sh` runs it on the program of each check. The same digest everywhere is
//! the evidence that every platform gives the same verdicts, failures and measurements on this
//! video. The reasons are in
//! `docs/adr/0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md`.

use std::env;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::read::GzDecoder;
use serde_json::Value;
use sha3::{Digest, Sha3_256};

use crate::dist;
use crate::ffmpeg::{self, cannot, hex};

/// The SHA3-256 digest of the JSON report on the generated video, without `tool_version`.
///
/// It changes when a result changes, which also changes a pinned Trace digest, or when the report
/// gains a field or changes its words. When `cargo xtask smoke-test` reports another digest, find
/// out which of these happened and why (the run prints the report), then put the new digest here
/// in the same change.
const REPORT_DIGEST: &str = "09f4f316718ddc65f3f32664c4e83805cb71ae9b48aaa998c78f343e0e98cc36";

/// The exit code `seizurecheck` gives when a rule set fails, which the video makes every rule set
/// do.
const EXIT_FAIL: i32 = 1;

const FRAMES_PER_SECOND: u16 = 25;
const WIDTH: u32 = 128;
const HEIGHT: u32 = 72;
const GREY: [u8; 3] = [128, 128, 128];
const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [255, 0, 0];

/// The smoke test's video changes state every second frame, 12.5 times a second, and fails every
/// rule set.
pub const FAST: u32 = 2;

/// The README's demo shows the same picture changing state once a second, which passes every
/// rule set, beside the smoke test's video (`docs/demo/record.sh`).
pub const SLOW: u32 = FRAMES_PER_SECOND as u32;

/// What the video shows, one second after another: a grey frame for 1 s; then for 2 s the left
/// half turns black and white every `frames_per_state` frames, a luminance flash over half the
/// screen at [`FAST`]; then for 2 s a square of 24 by 24 pixels turns saturated red and black at
/// the same pace, a red flash over 6.25% of the screen at [`FAST`]. The broadcast rule sets limit
/// the area to a quarter of the screen and the others to a quarter of a much smaller window, so
/// the rule sets fail on different parts.
fn picture(frame: u32, frames_per_state: u32) -> Vec<u8> {
    // At FAST, frames 0 and 1 of each group of four show one state, frames 2 and 3 the other.
    let even_state = (frame / frames_per_state).is_multiple_of(2);
    let mut rgb = GREY.repeat(usize::try_from(WIDTH * HEIGHT).expect("a small picture"));
    let mut paint = |columns: std::ops::Range<u32>, rows: std::ops::Range<u32>, colour: [u8; 3]| {
        for row in rows {
            for column in columns.clone() {
                let at = usize::try_from((row * WIDTH + column) * 3).expect("in the picture");
                rgb[at..at + 3].copy_from_slice(&colour);
            }
        }
    };
    let fps = u32::from(FRAMES_PER_SECOND);
    match frame / fps {
        0 => {}
        1 | 2 => paint(
            0..WIDTH / 2,
            0..HEIGHT,
            if even_state { BLACK } else { WHITE },
        ),
        _ => paint(88..112, 24..48, if even_state { RED } else { BLACK }),
    }
    rgb
}

/// The number of frames of the video: five seconds.
const FRAMES: u32 = 5 * FRAMES_PER_SECOND as u32;

/// Writes the video as an animated PNG, changing state every `frames_per_state` frames. PNG is
/// lossless, and at 25 frames per second every frame lasts exactly 4 hundredths of a second,
/// which FFmpeg reads without rounding.
pub fn write_video(path: &Path, frames_per_state: u32) -> Result<(), String> {
    let file = File::create(path).map_err(|error| cannot("create", path, &error))?;
    let encode = || -> Result<(), png::EncodingError> {
        let mut encoder = png::Encoder::new(BufWriter::new(file), WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_animated(FRAMES, 0)?;
        encoder.set_frame_delay(1, FRAMES_PER_SECOND)?;
        let mut writer = encoder.write_header()?;
        for frame in 0..FRAMES {
            writer.write_image_data(&picture(frame, frames_per_state))?;
        }
        writer.finish()
    };
    encode().map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// The digest of a JSON report without the field that names the version of seizurecheck, which
/// changes with every release and says nothing about the analysis.
pub fn report_digest(report: &str) -> Result<String, String> {
    let mut value: Value =
        serde_json::from_str(report).map_err(|error| format!("the report is not JSON: {error}"))?;
    value
        .as_object_mut()
        .and_then(|object| object.remove("tool_version"))
        .ok_or("the report has no tool_version")?;
    // serde_json writes the keys of an object in sorted order and numbers in their shortest
    // form, so the text depends on the values only.
    let text = value.to_string();
    Ok(hex(&Sha3_256::digest(text.as_bytes())))
}

/// Which program the check runs.
pub enum Program {
    /// The program of the checks: `cargo build` in the debug profile.
    Build,
    /// A program already built.
    Path(PathBuf),
    /// The program inside a release archive.
    Archive(PathBuf),
}

/// A directory of the check's own, removed when the value is dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        // A directory that stays behind in the temporary directory does no harm.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn unpack(archive: &Path, into: &Path) -> Result<PathBuf, String> {
    let file = File::open(archive).map_err(|error| cannot("open", archive, &error))?;
    tar::Archive::new(GzDecoder::new(file))
        .unpack(into)
        .map_err(|error| format!("cannot unpack {}: {error}", archive.display()))?;
    let name = archive
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".tar.gz"))
        .ok_or_else(|| format!("{} is not a .tar.gz archive", archive.display()))?;
    let top = into.join(name);
    let program = top.join(dist::program_file(name));
    if program.is_file() {
        Ok(program)
    } else {
        Err(format!(
            "{} has no program at {}",
            archive.display(),
            program.display()
        ))
    }
}

fn command_output(program: &Path, option: &str) -> Result<String, String> {
    let output = Command::new(program)
        .arg(option)
        .output()
        .map_err(|error| cannot("start", program, &error))?;
    if !output.status.success() {
        return Err(format!(
            "{} {option} exited with {}: {}{}",
            program.display(),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| {
        format!(
            "{} {option} did not print UTF-8: {error}",
            program.display()
        )
    })
}

fn check_guide_links(program: &Path) -> Result<(), String> {
    let path = program.with_file_name("README.txt");
    let readme = fs::read_to_string(&path).map_err(|error| cannot("read", &path, &error))?;
    let output = command_output(program, "--version")?;
    let version = output
        .trim_end()
        .strip_prefix("seizurecheck ")
        .ok_or_else(|| format!("unexpected version output: {output}"))?;
    let docs = format!("{}/blob/v{version}/docs", env!("CARGO_PKG_REPOSITORY"));
    let guide = format!("{docs}/reading-the-output.md");
    let limits = format!("{docs}/what-a-pass-does-not-cover.md");
    for url in [guide.as_str(), limits.as_str()] {
        if !readme.lines().any(|line| line.trim() == url) {
            return Err(format!("{} lacks {url}", path.display()));
        }
    }
    let recording = format!("{docs}/recording-web-content.md");
    let help = command_output(program, "--help")?;
    for url in [guide.as_str(), recording.as_str()] {
        if !help.lines().any(|line| line == url) {
            return Err(format!("{} --help lacks {url}", program.display()));
        }
    }
    Ok(())
}

/// Whether the archive `archive` holds a program for musl, the only one that allocates with mimalloc.
fn allocates_with_mimalloc(archive: &Path) -> bool {
    let name = archive.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.contains("-linux-musl."))
}

/// Checks that the program at `program` puts its own settings of mimalloc in force, on `video`.
///
/// The environment asks mimalloc to give no memory back at all, which the program's setting has to
/// replace. mimalloc's statistics then say how often it gave memory back: hundreds of times on this
/// video, and not once if the program left the setting out. Why the program has one:
/// `docs/adr/0661-the-musl-programs-allocate-with-mimalloc.md`.
fn check_allocator(program: &Path, video: &Path, directory: &Path) -> Result<(), String> {
    let output = Command::new(program)
        .current_dir(directory)
        .env("MIMALLOC_SHOW_STATS", "1")
        .env("MIMALLOC_PURGE_DELAY", "-1")
        .arg(video)
        .output()
        .map_err(|error| cannot("start", program, &error))?;
    let statistics = String::from_utf8_lossy(&output.stderr);
    match times_given_back(&statistics) {
        Some(times) if times > 0 => Ok(()),
        Some(_) => Err(format!(
            "{} gives no memory back when MIMALLOC_PURGE_DELAY asks for that, so its own setting of the allocator is not in force.",
            program.display()
        )),
        None => Err(format!(
            "{} prints no statistics of mimalloc with a line \"purges\":\n{statistics}",
            program.display()
        )),
    }
}

/// How often mimalloc gave memory back to the system, from the line `purges : 381` of its statistics.
fn times_given_back(statistics: &str) -> Option<u64> {
    statistics.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim() == "purges" {
            value.split_whitespace().next()?.parse().ok()
        } else {
            None
        }
    })
}

fn built_program(repository: &Path) -> Result<PathBuf, String> {
    ffmpeg::run(
        ffmpeg::cargo()
            .args(["build", "--locked", "--package", dist::PACKAGE])
            .current_dir(repository),
    )?;
    // Cargo resolves a relative CARGO_TARGET_DIR against the directory it builds in.
    Ok(repository
        .join(dist::target_directory(repository))
        .join("debug")
        .join(format!("{}{}", dist::PROGRAM, env::consts::EXE_SUFFIX)))
}

/// Runs the check and returns what to print on success.
pub fn check(repository: &Path, program: Program) -> Result<String, String> {
    let scratch =
        Scratch(env::temp_dir().join(format!("seizurecheck-smoke-{}", std::process::id())));
    let _ = fs::remove_dir_all(&scratch.0);
    fs::create_dir_all(&scratch.0).map_err(|error| cannot("create", &scratch.0, &error))?;
    let mut self_test = String::new();
    let with_mimalloc =
        matches!(&program, Program::Archive(archive) if allocates_with_mimalloc(archive));
    let program = match program {
        Program::Build => built_program(repository)?,
        Program::Path(path) => path,
        Program::Archive(archive) => {
            let program = unpack(&archive, &scratch.0.join("archive"))?;
            check_guide_links(&program)?;
            // The tests run the self-test of a program that is not in an archive.
            self_test = command_output(&program, "--self-test")?;
            program
        }
    };
    // The program runs in the scratch directory, so a relative path must not resolve there. A
    // bare name is looked up on PATH and stays as it is.
    let program = if program.components().count() > 1 {
        std::path::absolute(&program).map_err(|error| cannot("resolve", &program, &error))?
    } else {
        program
    };
    let video = scratch.0.join("smoke-test.png");
    write_video(&video, FAST)?;
    if with_mimalloc {
        check_allocator(&program, &video, &scratch.0)?;
    }
    let report = scratch.0.join("report.json");
    // The command writes its HTML report into the working directory without being asked.
    let output = Command::new(&program)
        .current_dir(&scratch.0)
        .arg("--json")
        .arg(&report)
        .arg(&video)
        .output()
        .map_err(|error| format!("cannot start {}: {error}", program.display()))?;
    let summary = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.code() != Some(EXIT_FAIL) {
        return Err(format!(
            "{} exited with {} where the video must fail ({EXIT_FAIL}).\n{summary}{}",
            program.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let html = scratch.0.join("smoke-test.png.seizurecheck.html");
    let page = fs::read_to_string(&html).map_err(|error| cannot("read", &html, &error))?;
    if !page.starts_with("<!DOCTYPE html>") {
        return Err(format!(
            "{} holds no HTML report.\n{summary}",
            html.display()
        ));
    }
    let text = fs::read_to_string(&report).map_err(|error| cannot("read", &report, &error))?;
    let digest = report_digest(&text)?;
    if digest == REPORT_DIGEST {
        Ok(format!(
            "{summary}\n{self_test}{} gives the pinned report on the generated video: SHA3-256 {digest}",
            program.display()
        ))
    } else {
        Err(format!(
            "{summary}\n{text}\n\n{} gives a report with the SHA3-256 digest {digest}, and xtask/src/smoke.rs pins {REPORT_DIGEST}. If a result or the report changed on purpose, put the new digest into REPORT_DIGEST; otherwise this platform analyses differently.",
            program.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_ignores_the_tool_version_and_the_order_of_keys() {
        let first = report_digest(r#"{"tool_version":"0.1.0","b":1,"a":[0.5,"x"]}"#);
        let second = report_digest(r#"{"a":[0.5,"x"],"b":1,"tool_version":"2.0.0"}"#);
        assert_eq!(first, second);
        assert_ne!(
            first,
            report_digest(r#"{"tool_version":"0.1.0","b":2,"a":[0.5,"x"]}"#)
        );
    }

    #[test]
    fn only_the_archives_for_musl_have_mimalloc() {
        for (name, expected) in [
            (
                "dist/seizurecheck-1.0.0-x86_64-unknown-linux-musl.tar.gz",
                true,
            ),
            (
                "dist/seizurecheck-1.0.0-aarch64-unknown-linux-musl.tar.gz",
                true,
            ),
            ("dist/seizurecheck-1.0.0-aarch64-apple-darwin.tar.gz", false),
            ("dist/seizurecheck-1.0.0-x86_64-pc-windows-msvc.zip", false),
        ] {
            assert_eq!(allocates_with_mimalloc(Path::new(name)), expected, "{name}");
        }
    }

    #[test]
    fn the_statistics_say_how_often_memory_went_back() {
        let statistics = "  purged      :    63.5 MiB\n  commits     :     0      \n  purges      :   381      \n";
        assert_eq!(times_given_back(statistics), Some(381));
        let none = "  purged      :     0      \n  purges      :     0      \n";
        assert_eq!(times_given_back(none), Some(0));
        assert_eq!(times_given_back("seizurecheck 1.0.0\n"), None);
    }

    #[test]
    fn refuses_a_report_without_a_tool_version() {
        assert!(report_digest(r#"{"b":1}"#).is_err());
    }

    #[test]
    fn the_video_flashes_where_the_description_says() {
        let at = |frame: u32, column: u32, row: u32| {
            let rgb = picture(frame, FAST);
            let index = usize::try_from((row * WIDTH + column) * 3).expect("in the picture");
            [rgb[index], rgb[index + 1], rgb[index + 2]]
        };
        assert_eq!(at(0, 10, 10), GREY);
        assert_eq!(at(25, 10, 10), BLACK);
        assert_eq!(at(26, 10, 10), WHITE);
        assert_eq!(at(28, 10, 10), BLACK);
        assert_eq!(at(25, 100, 10), GREY);
        assert_eq!(at(75, 100, 30), BLACK);
        assert_eq!(at(77, 100, 30), RED);
        assert_eq!(at(77, 10, 10), GREY);
    }

    #[test]
    fn the_slow_video_changes_state_once_a_second() {
        let at = |frame: u32, column: u32, row: u32| {
            let rgb = picture(frame, SLOW);
            let index = usize::try_from((row * WIDTH + column) * 3).expect("in the picture");
            [rgb[index], rgb[index + 1], rgb[index + 2]]
        };
        assert_eq!(at(0, 10, 10), GREY);
        assert_eq!(at(26, 10, 10), WHITE);
        assert_eq!(at(49, 10, 10), WHITE);
        assert_eq!(at(50, 10, 10), BLACK);
        assert_eq!(at(77, 100, 30), BLACK);
        assert_eq!(at(99, 100, 30), BLACK);
        assert_eq!(at(100, 100, 30), RED);
    }
}
