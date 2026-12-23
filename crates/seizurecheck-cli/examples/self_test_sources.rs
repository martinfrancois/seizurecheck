//! Writes the videos that `self-test/generate.sh` encodes into the clips of `--self-test`.
//!
//! ```sh
//! cargo run -p seizurecheck-cli --example self_test_sources -- <directory> <clip>...
//! ```
//!
//! A clip is `<set>-<test>` for a video of the Trace Center's test media, such as
//! `broadcast_30fps_01-a001f008`, or `pattern-<id>` for a test of the pattern set, such as
//! `pattern-pairs-5`. Each becomes `<clip>.apng`, a lossless animated PNG, because the raw frames
//! of one clip take about 300 MB.

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::process::ExitCode;

use seizurecheck_testgen::pattern::PatternSet;
use seizurecheck_testgen::{Rational, SharedFrame, TraceMedia};

/// Writes frames of 8-bit RGB as an animated PNG.
fn write(
    path: &Path,
    (width, height): (u32, u32),
    rate: Rational,
    count: usize,
    mut next: impl FnMut() -> Option<SharedFrame>,
) -> Result<(), Box<dyn Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_animated(u32::try_from(count)?, 0)?;
    encoder.set_frame_delay(
        u16::try_from(rate.denominator)?,
        u16::try_from(rate.numerator)?,
    )?;
    let mut writer = encoder.write_header()?;
    while let Some(frame) = next() {
        let rgb = frame
            .samples
            .eight()
            .ok_or("a frame has more than 8 bits")?;
        writer.write_image_data(rgb)?;
    }
    Ok(writer.finish()?)
}

fn write_clip(directory: &Path, clip: &str) -> Result<(), Box<dyn Error>> {
    let path = directory.join(format!("{clip}.apng"));
    if let Some(id) = clip.strip_prefix("pattern-") {
        let set = PatternSet::synthetic()?;
        let test = set.get(id).ok_or("the pattern set has no such test")?;
        let mut frames = test.frames()?;
        let count = usize::try_from(test.frames)?;
        write(
            &path,
            (test.width, test.height),
            test.frame_rate(),
            count,
            || frames.next_shared(),
        )
    } else {
        let (set, name) = clip.split_once('-').ok_or("a clip is <set>-<test>")?;
        let media = TraceMedia::vendored()?;
        let test = media.test(set, name).ok_or("Trace has no such test")?;
        let definition = media.definition(test)?;
        let mut frames = definition.frames()?;
        write(
            &path,
            (definition.width, definition.height),
            definition.frame_rate,
            definition.frame_count(),
            || frames.next_shared(),
        )
    }
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let Some(directory) = arguments.next() else {
        eprintln!("usage: self_test_sources <directory> <clip>...");
        return ExitCode::from(2);
    };
    for clip in arguments {
        if let Err(error) = write_clip(Path::new(&directory), &clip) {
            eprintln!("{clip}: {error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
