//! Runs the built `psecheck` binary on inputs the tests write themselves.

#![expect(
    dead_code,
    reason = "each test file uses some of the helpers, and none uses all"
)]

use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::BufWriter;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;

use serde_json::Value;

/// Runs `psecheck` with `arguments` on this test's share of the processors and waits for it to
/// end.
pub fn psecheck<I, S>(arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    command()
        .args(["--threads", &threads_per_test().to_string()])
        .args(arguments)
        .output()
        .expect("the psecheck binary starts")
}

/// Runs `psecheck` with exactly `arguments` and waits for it to end: for a test that needs its
/// exact arguments, such as `--help` alone, no argument at all or `--threads`, or for a command
/// that runs with no other beside it.
pub fn psecheck_as_given<I, S>(arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    command()
        .args(arguments)
        .output()
        .expect("the psecheck binary starts")
}

/// The `psecheck` binary of this build, without `NO_COLOR` from the environment.
fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_psecheck"));
    command.env_remove("NO_COLOR");
    command
}

/// The threads of one command. The tests of a file run side by side, one per processor unless
/// `RUST_TEST_THREADS` says otherwise, and a command without `--threads` starts one thread per
/// processor, so each gets an equal share, at least one, and the commands of a file together
/// start no more threads than there are processors. `cargo test -- --test-threads N` is not read
/// here; the commands then take fewer threads than they could. See
/// `docs/adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md`.
fn threads_per_test() -> NonZeroUsize {
    let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let tests_at_once = env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|threads| threads.parse::<NonZeroUsize>().ok())
        .unwrap_or(processors);
    NonZeroUsize::new(processors.get() / tests_at_once.get()).unwrap_or(NonZeroUsize::MIN)
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("psecheck writes UTF-8")
}

pub fn stdout(output: &Output) -> String {
    text(&output.stdout)
}

pub fn stderr(output: &Output) -> String {
    text(&output.stderr)
}

/// Asserts that the run gave no verdict: exit code 2, nothing on standard output, and a reason
/// on standard error that says so.
pub fn assert_no_verdict(output: &Output) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), "");
    assert!(
        stderr(output).contains("no verdict"),
        "stderr was: {}",
        stderr(output)
    );
}

/// An empty directory of this test's own under Cargo's directory for test output.
pub fn scratch(test: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("psecheck-cli")
        .join(test);
    if directory.exists() {
        fs::remove_dir_all(&directory).expect("the old scratch directory is removed");
    }
    fs::create_dir_all(&directory).expect("the scratch directory is created");
    directory
}

/// A file of the decoder's test fixtures.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../psecheck-decode/tests/fixtures/media")
        .join(name)
}

/// A picture of 8-bit sRGB pixels, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Picture {
    /// Every pixel in one colour.
    pub fn filled(width: u32, height: u32, colour: [u8; 3]) -> Self {
        let pixels = usize::try_from(width * height).expect("a small picture");
        Self {
            width,
            height,
            rgb: colour.repeat(pixels),
        }
    }

    /// The picture with the rectangle at `left`, `top` of `width` by `height` pixels painted
    /// in `colour`.
    pub fn with_rectangle(
        mut self,
        (left, top, width, height): (u32, u32, u32, u32),
        colour: [u8; 3],
    ) -> Self {
        for row in top..top + height {
            for column in left..left + width {
                let at = usize::try_from((row * self.width + column) * 3).expect("in the picture");
                self.rgb[at..at + 3].copy_from_slice(&colour);
            }
        }
        self
    }
}

pub const BLACK: [u8; 3] = [0, 0, 0];
pub const WHITE: [u8; 3] = [255, 255, 255];
pub const GREY: [u8; 3] = [128, 128, 128];

/// Writes the pictures as an animated PNG that shows each for about `1 / frames_per_second`
/// seconds, as [`Apng`] says, and loops for ever. PNG is lossless, so the decoder gives back exactly these samples, which
/// `the_test_inputs_decode_to_the_samples_they_were_written_with` shows.
pub fn write_apng<'a>(
    path: &Path,
    frames_per_second: u16,
    pictures: impl ExactSizeIterator<Item = &'a Picture>,
) {
    let count = u32::try_from(pictures.len()).expect("a countable number of pictures");
    let mut pictures = pictures.peekable();
    let first = pictures.peek().expect("at least one picture");
    let (width, height) = (first.width, first.height);
    let mut apng = Apng::create(path, width, height, count, frames_per_second);
    for picture in pictures {
        apng.push(picture);
    }
    apng.finish();
}

/// The unit of the frame delays: FFmpeg reads an animated PNG in ticks of 1/100,000 s, so a
/// delay in these units becomes a whole number of ticks.
const DELAY_UNITS_PER_SECOND: u64 = 50_000;

/// An animated PNG being written one frame at a time. A single picture is written as a plain
/// PNG.
///
/// A delay of 1/30 s would reach the analysis as 3,333 ticks, so 30 frames would last 0.9999 s
/// and a count at the edge of one second would change. Each delay is therefore the difference of
/// two frame times rounded to the delay unit: every frame is shown within 10 microseconds of its
/// time on the exact grid, and any `frames_per_second` frames last exactly one second.
pub struct Apng {
    width: u32,
    height: u32,
    frames_per_second: u64,
    /// A plain PNG has no delay to set.
    animated: bool,
    written: u64,
    writer: png::Writer<BufWriter<File>>,
}

impl Apng {
    pub fn create(
        path: &Path,
        width: u32,
        height: u32,
        frames: u32,
        frames_per_second: u16,
    ) -> Self {
        let file = BufWriter::new(File::create(path).expect("the test input is created"));
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        if frames > 1 {
            encoder
                .set_animated(frames, 0)
                .expect("an animation of at least one frame");
        }
        Self {
            width,
            height,
            frames_per_second: u64::from(frames_per_second),
            animated: frames > 1,
            written: 0,
            writer: encoder.write_header().expect("the PNG header is written"),
        }
    }

    /// When frame `index` starts, in delay units, rounded to the nearest unit.
    fn start(&self, index: u64) -> u64 {
        (2 * index * DELAY_UNITS_PER_SECOND + self.frames_per_second) / (2 * self.frames_per_second)
    }

    pub fn push(&mut self, picture: &Picture) {
        assert_eq!((picture.width, picture.height), (self.width, self.height));
        let delay = self.start(self.written + 1) - self.start(self.written);
        if self.animated {
            self.writer
                .set_frame_delay(
                    u16::try_from(delay).expect("a delay below 1.3 s"),
                    u16::try_from(DELAY_UNITS_PER_SECOND).expect("a unit that fits"),
                )
                .expect("a frame delay");
        }
        self.writer
            .write_image_data(&picture.rgb)
            .expect("the frame is written");
        self.written += 1;
    }

    pub fn finish(self) {
        self.writer.finish().expect("the PNG file is complete");
    }
}

/// The pictures of a video that switches every frame between `even` and `odd`, `frames` in all.
pub fn alternating(even: &Picture, odd: &Picture, frames: usize) -> Vec<Picture> {
    (0..frames)
        .map(|index| if index % 2 == 0 { even } else { odd }.clone())
        .collect()
}

/// The JSON report on standard output.
pub fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).expect("standard output holds a JSON report")
}

/// The JSON report in a file.
pub fn json_file(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).expect("the JSON report exists"))
        .expect("the file holds a JSON report")
}

/// The identifiers of the rule sets in a JSON report, in its order.
pub fn rule_set_ids(report: &Value) -> Vec<String> {
    report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .map(|rule_set| rule_set["id"].as_str().expect("an identifier").to_owned())
        .collect()
}

/// The entry of `id` in a JSON report.
pub fn rule_set<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .find(|rule_set| rule_set["id"] == id)
        .unwrap_or_else(|| panic!("the report has no entry for {id}"))
}

/// The identifiers of the interpretations an entry lists.
pub fn interpretation_ids(rule_set: &Value) -> Vec<String> {
    rule_set["interpretations"]
        .as_array()
        .expect("a list of interpretations")
        .iter()
        .map(|interpretation| interpretation["id"].as_str().expect("an id").to_owned())
        .collect()
}
