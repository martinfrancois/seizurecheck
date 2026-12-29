//! Runs the built `seizurecheck` binary on inputs the tests write themselves.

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
use std::process::{Command, Output, Stdio};
use std::thread;

use serde_json::Value;

/// Runs `seizurecheck` with `arguments` on this test's share of the processors and waits for it to
/// end.
pub fn seizurecheck<I, S>(arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = command();
    command
        .args(["--threads", &threads_per_test().to_string()])
        .args(arguments);
    in_a_directory_of_its_own(command)
}

/// Runs `seizurecheck` with exactly `arguments` and waits for it to end: for a test that needs its
/// exact arguments, such as `--help` alone, no argument at all or `--threads`, or for a command
/// that runs with no other beside it.
pub fn seizurecheck_as_given<I, S>(arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = command();
    command.args(arguments);
    in_a_directory_of_its_own(command)
}

/// Runs `seizurecheck` with `arguments` on this test's share of the processors in `directory`,
/// where a run writes its automatic HTML report, and waits for it to end.
pub fn seizurecheck_in<I, S>(directory: &Path, arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    command()
        .current_dir(directory)
        .args(["--threads", &threads_per_test().to_string()])
        .args(arguments)
        .output()
        .expect("the seizurecheck binary starts")
}

/// Runs `seizurecheck` as [`seizurecheck`] does, with `environment` set.
pub fn seizurecheck_with<I, S>(environment: &[(&str, &str)], arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = command();
    command
        .envs(environment.iter().copied())
        .args(["--threads", &threads_per_test().to_string()])
        .args(arguments);
    in_a_directory_of_its_own(command)
}

/// Runs `seizurecheck` in `directory` with exactly `arguments` and with its standard output going
/// to `standard_output`.
pub fn seizurecheck_to<I, S>(
    standard_output: impl Into<Stdio>,
    directory: &Path,
    arguments: I,
) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    command()
        .current_dir(directory)
        .args(arguments)
        .stdout(standard_output)
        .output()
        .expect("the seizurecheck binary starts")
}

/// Runs `seizurecheck` with its standard output going to a pipe whose reader is gone before the
/// command starts, so that its first write already finds nobody reading.
pub fn seizurecheck_without_a_reader<I, S>(directory: &Path, arguments: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let (reader, writer) = std::io::pipe().expect("a pipe opens");
    drop(reader);
    seizurecheck_to(writer, directory, arguments)
}

/// The `seizurecheck` binary of this build, without the variables that switch colour on or off
/// from the environment: `NO_COLOR`, and `CLICOLOR` and `CLICOLOR_FORCE`, which anstream reads.
fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_seizurecheck"));
    command
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR")
        .env_remove("CLICOLOR_FORCE");
    command
}

/// Runs `command` in a new empty directory and removes the directory afterwards, so the HTML
/// report a run writes without being asked lands neither in the repository nor beside a test's
/// other files.
fn in_a_directory_of_its_own(mut command: Command) -> Output {
    let directory =
        tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("the run directory is created");
    command
        .current_dir(directory.path())
        .output()
        .expect("the seizurecheck binary starts")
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
    NonZeroUsize::new(processors.get() / tests_at_once).unwrap_or(NonZeroUsize::MIN)
}

/// The rule sets of a summary with their verdict words, in the order the summary gives them, from
/// each line after the first that starts with a verdict's symbol: ✘ before "fail", ✔ before
/// "pass".
pub fn summary_verdicts(summary: &str) -> Vec<(String, String)> {
    summary
        .lines()
        .skip(1)
        .filter_map(|line| {
            let (symbol, rest) = line
                .strip_prefix("✘ ")
                .map(|rest| ("✘", rest))
                .or_else(|| line.strip_prefix("✔ ").map(|rest| ("✔", rest)))?;
            let (name, after) = rest.split_once("  ")?;
            let verdict = after.trim_start().split(' ').next()?;
            assert_eq!(
                (symbol, verdict),
                if symbol == "✘" {
                    ("✘", "fail")
                } else {
                    ("✔", "pass")
                },
                "{line}"
            );
            Some((name.to_owned(), verdict.to_owned()))
        })
        .collect()
}

/// The values of a summary's footer lines labelled `label`, such as "Note", each with the lines
/// that continue it joined by spaces, so a test reads a value whatever its wrap.
pub fn labelled_values(summary: &str, label: &str) -> Vec<String> {
    let head = format!("{label:13}");
    let indent = " ".repeat(13);
    let mut values: Vec<String> = Vec::new();
    let mut inside = false;
    for line in summary.lines() {
        if let Some(value) = line.strip_prefix(&head).filter(|_| !label.is_empty()) {
            values.push(value.to_owned());
            inside = true;
        } else if let Some(more) = line.strip_prefix(&indent).filter(|_| inside) {
            if let Some(last) = values.last_mut() {
                last.push(' ');
                last.push_str(more);
            }
        } else {
            inside = false;
        }
    }
    values
}

/// The rows of the rule set `name` in a summary, one for each failure and warning it shows:
/// the time span, and the words with the lines they wrap over joined by spaces.
pub fn rows_of(summary: &str, name: &str) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    let block = summary
        .lines()
        .skip_while(|line| {
            !(line.starts_with(&format!("✘ {name} ")) || line.starts_with(&format!("✔ {name} ")))
        })
        .enumerate()
        .take_while(|(index, line)| *index == 0 || line.starts_with(' '))
        .map(|(_, line)| line);
    for line in block {
        let columns: Vec<&str> = line
            .split("  ")
            .map(str::trim)
            .filter(|column| !column.is_empty())
            .collect();
        // A row starts with its span, two times with a dash between them.
        match columns.iter().position(|column| {
            column.contains('–') && column.starts_with(|first: char| first.is_ascii_digit())
        }) {
            Some(at) => rows.push((columns[at].to_owned(), columns[at + 1..].join("  "))),
            None => {
                if let Some((_, words)) = rows.last_mut() {
                    words.push(' ');
                    words.push_str(line.trim());
                }
            }
        }
    }
    rows
}

/// The words of the row of the rule set `name` whose words start with `head`.
pub fn row_of(summary: &str, name: &str, head: &str) -> (String, String) {
    rows_of(summary, name)
        .into_iter()
        .find(|(_, words)| words.starts_with(head))
        .unwrap_or_else(|| panic!("no row {head} under {name} in:\n{summary}"))
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("seizurecheck writes UTF-8")
}

pub fn stdout(output: &Output) -> String {
    text(&output.stdout)
}

pub fn stderr(output: &Output) -> String {
    text(&output.stderr)
}

/// Asserts that the run refused the file: exit code 2, nothing on standard output, and a reason
/// that says there is no verdict on standard error.
pub fn assert_refused(output: &Output) {
    assert_without_a_verdict(output, 2);
}

/// Asserts that the run could not finish, which says nothing about the file: as
/// [`assert_refused`], with exit code 3.
pub fn assert_unfinished(output: &Output) {
    assert_without_a_verdict(output, 3);
}

fn assert_without_a_verdict(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stderr: {}",
        stderr(output)
    );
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
        .join("seizurecheck-cli")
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
        .join("../seizurecheck-decode/tests/fixtures/media")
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

/// Writes the pictures as an animated PNG that shows each for `1 / frames_per_second` seconds and
/// loops for ever. PNG is lossless, so the decoder gives back exactly these samples, which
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

/// The colour chunks a test PNG carries before its first frame.
#[derive(Clone, Copy, Debug)]
pub enum ColourChunks {
    /// No colour chunk.
    None,
    /// An `sRGB` chunk alone.
    Srgb,
    /// A `gAMA` chunk with this value, which PNG stores as the exponent times 100,000, and,
    /// when `bt709` is set, a `cHRM` chunk with the primaries and white of BT.709.
    Gamma { scaled: u32, bt709: bool },
    /// These chunks, each as its type and its data, in this order after the chunks the encoder
    /// writes before the first frame.
    Chunks(&'static [(&'static [u8; 4], &'static [u8])]),
    /// An ICC profile before a separate default image and an optional second profile after it.
    SeparateDefault {
        profile: &'static [u8],
        late: Option<&'static [u8]>,
    },
}

/// The `gAMA` value of 1 / 2.2, as PNG encoders write it.
pub const GAMMA_OF_2_2: u32 = 45_455;

/// The type and the data of each chunk of the PNG file at `path`, in file order.
pub fn chunks(path: &Path) -> Vec<(String, Vec<u8>)> {
    let bytes = fs::read(path).expect("the PNG file is read");
    let mut chunks = Vec::new();
    // After the signature of 8 bytes, a chunk is its length, its type, its data and a CRC.
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
        let data = at + 8..at + 8 + usize::try_from(length).expect("a chunk length fits");
        let kind = String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned();
        at = data.end + 4;
        chunks.push((kind, bytes[data].to_vec()));
    }
    chunks
}

/// The chromaticities of ITU-R BT.709-6, items 1.3 and 1.4, which sRGB shares, as PNG stores
/// them: times 100,000.
fn bt709_chromaticities() -> png::SourceChromaticities {
    let point = |x, y| {
        (
            png::ScaledFloat::from_scaled(x),
            png::ScaledFloat::from_scaled(y),
        )
    };
    png::SourceChromaticities {
        white: point(31_270, 32_900),
        red: point(64_000, 33_000),
        green: point(30_000, 60_000),
        blue: point(15_000, 6_000),
    }
}

/// An animated PNG being written one frame at a time, each frame with a delay of
/// `1 / frames_per_second` seconds, which the decoder reads at that fraction. A single picture
/// is written as a plain PNG.
pub struct Apng {
    width: u32,
    height: u32,
    frames_per_second: u16,
    /// A plain PNG has no delay to set.
    animated: bool,
    writer: png::Writer<BufWriter<File>>,
}

impl Apng {
    /// An animated PNG that states it plays for ever.
    pub fn create(
        path: &Path,
        width: u32,
        height: u32,
        frames: u32,
        frames_per_second: u16,
    ) -> Self {
        Self::create_playing(path, width, height, frames, frames_per_second, 0)
    }

    /// An animated PNG that states it plays `plays` times, 0 for ever.
    pub fn create_playing(
        path: &Path,
        width: u32,
        height: u32,
        frames: u32,
        frames_per_second: u16,
        plays: u32,
    ) -> Self {
        Self::create_stating(
            path,
            width,
            height,
            frames,
            frames_per_second,
            plays,
            ColourChunks::None,
        )
    }

    /// An animated PNG that states it plays `plays` times, 0 for ever, with the colour chunks
    /// `colour` before its first frame.
    pub fn create_stating(
        path: &Path,
        width: u32,
        height: u32,
        frames: u32,
        frames_per_second: u16,
        plays: u32,
        colour: ColourChunks,
    ) -> Self {
        let file = BufWriter::new(File::create(path).expect("the test input is created"));
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        // Sub avoids adaptive-filter heuristics while turning flat-colour runs into zeros that
        // `fdeflate` compresses into tiny chunks for fast FFmpeg decoding.
        encoder.set_filter(png::Filter::Sub);
        match colour {
            ColourChunks::None | ColourChunks::Chunks(_) | ColourChunks::SeparateDefault { .. } => {
            }
            ColourChunks::Srgb => encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual),
            ColourChunks::Gamma { scaled, bt709 } => {
                encoder.set_source_gamma(png::ScaledFloat::from_scaled(scaled));
                if bt709 {
                    encoder.set_source_chromaticities(bt709_chromaticities());
                }
            }
        }
        if frames > 1 {
            encoder
                .set_animated(frames, plays)
                .expect("an animation of at least one frame");
        }
        if matches!(colour, ColourChunks::SeparateDefault { .. }) {
            encoder
                .set_sep_def_img(true)
                .expect("the default image precedes the animation");
        }
        let mut writer = encoder.write_header().expect("the PNG header is written");
        if let ColourChunks::SeparateDefault { profile, late } = colour {
            writer
                .write_chunk(png::chunk::iCCP, profile)
                .expect("the header states its profile");
            writer
                .write_image_data(&Picture::filled(width, height, BLACK).rgb)
                .expect("the separate default image is written");
            if let Some(data) = late {
                writer
                    .write_chunk(png::chunk::iCCP, data)
                    .expect("the second profile follows the default image");
            }
        }
        if let ColourChunks::Chunks(chunks) = colour {
            for &(kind, data) in chunks {
                writer
                    .write_chunk(png::chunk::ChunkType(*kind), data)
                    .expect("a chunk before the first frame is written");
            }
        }
        Self {
            width,
            height,
            frames_per_second,
            animated: frames > 1,
            writer,
        }
    }

    pub fn push(&mut self, picture: &Picture) {
        self.push_for(picture, (1, self.frames_per_second));
    }

    /// Writes `picture` with a delay of `numerator / denominator` seconds.
    pub fn push_for(&mut self, picture: &Picture, (numerator, denominator): (u16, u16)) {
        assert_eq!((picture.width, picture.height), (self.width, self.height));
        self.push_rgb(&picture.rgb, (numerator, denominator));
    }

    /// Writes packed 8-bit R'G'B' bytes with a delay of `numerator / denominator` seconds.
    pub fn push_rgb(&mut self, rgb: &[u8], (numerator, denominator): (u16, u16)) {
        assert_eq!(
            rgb.len(),
            usize::try_from(self.width * self.height * 3).expect("frame size fits")
        );
        if self.animated {
            self.writer
                .set_frame_delay(numerator, denominator)
                .expect("a frame delay");
        }
        self.writer
            .write_image_data(rgb)
            .expect("the frame is written");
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

/// Writes a grey video with two bursts of stripes that move, far apart. The kept frames don't cover
/// both, so a check with enough memory and threads replays them from the file. The grey frames are
/// all the same, so it has to read from the first frame through the second burst in one stretch. The
/// gap between the bursts is longer than the 200 frames from which a worker tries to skip it.
pub fn write_two_bursts_of_stripes(path: &Path) {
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
    write_apng(path, 24, pictures.into_iter());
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

/// The identifiers of what a JSON report says a pass does not cover, in its order.
pub fn not_covered_ids(report: &Value) -> Vec<&str> {
    not_covered(report)
        .map(|entry| entry["id"].as_str().expect("an identifier"))
        .collect()
}

/// What a JSON report says of `id` in the list of what a pass does not cover.
pub fn not_covered_text<'a>(report: &'a Value, id: &str) -> &'a str {
    not_covered(report)
        .find(|entry| entry["id"] == id)
        .unwrap_or_else(|| panic!("no entry for {id}: {}", report["not_covered"]))["text"]
        .as_str()
        .expect("a text")
}

/// The kinds of flashing a JSON report names as not checked.
pub fn not_checked(report: &Value) -> Vec<&str> {
    let kinds = [
        "moving-flashes",
        "flashes-between-fields",
        "other-field-order",
    ];
    let mut ids = not_covered_ids(report);
    ids.retain(|id| kinds.contains(id));
    ids
}

fn not_covered(report: &Value) -> impl Iterator<Item = &Value> {
    report["not_covered"]
        .as_array()
        .expect("a list of what a pass does not cover")
        .iter()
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

/// Writes a file as [`write_ycbcr`] does, of full-range pictures that are one grey each: the luma of
/// `lumas` and neutral chroma.
pub fn write_ycbcr_greys(
    path: &Path,
    (width, height): (u32, u32),
    frames_per_second: u16,
    lumas: &[u8],
    transfer: u8,
) {
    let luma_samples = usize::try_from(width * height).expect("a small picture");
    let pictures = lumas.iter().map(|&luma| {
        let mut picture = vec![luma; luma_samples];
        picture.resize(luma_samples * 3 / 2, 128);
        picture
    });
    let full = 2;
    write_ycbcr(
        path,
        (width, height),
        frames_per_second,
        (full, transfer),
        pictures,
    );
}

/// Writes a Matroska file of uncompressed Y'CbCr 4:2:0 pictures, BT.709 primaries and matrix, whose
/// colour element states the Matroska range code `range` (1 narrow, 2 full) and the ITU-T H.273
/// transfer code `transfer`. A picture is its plane of luma and then its two of chroma. It shows
/// each for `1 / frames_per_second` seconds. The samples are stored as they are, so the decoder
/// gives back exactly these values.
pub fn write_ycbcr(
    path: &Path,
    (width, height): (u32, u32),
    frames_per_second: u16,
    (range, transfer): (u8, u8),
    pictures: impl Iterator<Item = Vec<u8>>,
) {
    assert!(width % 2 == 0 && height % 2 == 0, "4:2:0 needs even sides");
    let colour = [
        ebml(&[0x55, 0xB1], &[1]),        // MatrixCoefficients: BT.709
        ebml(&[0x55, 0xB9], &[range]),    // Range
        ebml(&[0x55, 0xBA], &[transfer]), // TransferCharacteristics
        ebml(&[0x55, 0xBB], &[1]),        // Primaries: BT.709
    ]
    .concat();
    let video = [
        ebml(&[0xB0], &width.to_be_bytes()),  // PixelWidth
        ebml(&[0xBA], &height.to_be_bytes()), // PixelHeight
        ebml(&[0x2E, 0xB5, 0x24], b"I420"),   // ColourSpace
        ebml(&[0x55, 0xB0], &colour),         // Colour
    ]
    .concat();
    let frame_nanoseconds = 1_000_000_000 / u64::from(frames_per_second);
    let track = [
        ebml(&[0xD7], &[1]),                                         // TrackNumber
        ebml(&[0x73, 0xC5], &[1]),                                   // TrackUID
        ebml(&[0x83], &[1]),                                         // TrackType: video
        ebml(&[0x86], b"V_UNCOMPRESSED"),                            // CodecID
        ebml(&[0x23, 0xE3, 0x83], &frame_nanoseconds.to_be_bytes()), // DefaultDuration
        ebml(&[0xE0], &video),                                       // Video
    ]
    .concat();
    let samples = usize::try_from(width * height / 2 * 3).expect("a small picture");
    // A block states its time in 16 bits from the start of its cluster.
    let mut clusters: Vec<(u64, Vec<u8>)> = Vec::new();
    for (index, picture) in pictures.enumerate() {
        assert_eq!(picture.len(), samples, "the three planes of a picture");
        let milliseconds =
            u64::try_from(index).expect("a countable frame") * 1000 / u64::from(frames_per_second);
        if clusters
            .last()
            .is_none_or(|(start, _)| milliseconds - start > 30_000)
        {
            let timestamp = ebml(&[0xE7], &milliseconds.to_be_bytes());
            clusters.push((milliseconds, timestamp));
        }
        let (start, cluster) = clusters.last_mut().expect("a cluster");
        let mut block = vec![0x81]; // track 1
        block.extend_from_slice(
            &i16::try_from(milliseconds - *start)
                .expect("a time a cluster holds")
                .to_be_bytes(),
        );
        block.push(0x80); // a key frame
        block.extend_from_slice(&picture);
        cluster.extend(ebml(&[0xA3], &block)); // SimpleBlock
    }
    let info = [
        ebml(&[0x2A, 0xD7, 0xB1], &1_000_000_u32.to_be_bytes()), // TimestampScale: 1 ms
        ebml(&[0x4D, 0x80], b"seizurecheck tests"),              // MuxingApp
        ebml(&[0x57, 0x41], b"seizurecheck tests"),              // WritingApp
    ]
    .concat();
    let segment = [
        ebml(&[0x15, 0x49, 0xA9, 0x66], &info), // Info
        ebml(&[0x16, 0x54, 0xAE, 0x6B], &ebml(&[0xAE], &track)), // Tracks, TrackEntry
        clusters
            .iter()
            .flat_map(|(_, cluster)| ebml(&[0x1F, 0x43, 0xB6, 0x75], cluster)) // Cluster
            .collect(),
    ]
    .concat();
    let header = [
        ebml(&[0x42, 0x86], &[1]),        // EBMLVersion
        ebml(&[0x42, 0xF7], &[1]),        // EBMLReadVersion
        ebml(&[0x42, 0xF2], &[4]),        // EBMLMaxIDLength
        ebml(&[0x42, 0xF3], &[8]),        // EBMLMaxSizeLength
        ebml(&[0x42, 0x82], b"matroska"), // DocType
        ebml(&[0x42, 0x87], &[4]),        // DocTypeVersion
        ebml(&[0x42, 0x85], &[2]),        // DocTypeReadVersion
    ]
    .concat();
    let file = [
        ebml(&[0x1A, 0x45, 0xDF, 0xA3], &header),
        ebml(&[0x18, 0x53, 0x80, 0x67], &segment),
    ]
    .concat();
    fs::write(path, file).expect("the Matroska file is written");
}

/// One EBML element: its ID, its size in eight bytes and its data.
fn ebml(id: &[u8], data: &[u8]) -> Vec<u8> {
    let size = u64::try_from(data.len()).expect("a small element");
    assert!(size < 1 << 56, "the size fits seven bytes");
    let mut element = id.to_vec();
    element.push(0x01);
    element.extend_from_slice(&size.to_be_bytes()[1..]);
    element.extend_from_slice(data);
    element
}
