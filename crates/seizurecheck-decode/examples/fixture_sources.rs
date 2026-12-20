//! Writes the raw files that `tests/fixtures/generate.sh` encodes into the decoder fixtures.
//!
//! ```sh
//! cargo run -p seizurecheck-decode --example fixture_sources -- <directory>
//! ```
//!
//! Each file is `<pixel format>-<width>x<height>.raw` and holds the frames of the test
//! definition in `tests/support/pattern.rs`, in the layout `tests/support/rawformat.rs` gives
//! for that pixel format. The tests render the same definition again and compare.
//! The `bt2020-cl-` files instead hold independent constant-luminance vectors described
//! in the fixture README. Their literals do not call the production colour converter.
//! The `.m2v` files in `field-pictures` are whole MPEG-2 streams coded as field pictures, which
//! no encoder in the container of `generate.sh` writes: `tests/support/field_pictures.rs`. The
//! `.h264` files there are H.264 streams of that kind: `tests/support/h264_field_pictures.rs`.

#[path = "../tests/support/mod.rs"]
#[expect(
    dead_code,
    reason = "the example uses a part of the code it shares with the tests"
)]
mod support;

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use support::rawformat::{self, Picture, RawFormat};
use support::{field_pictures, h264_field_pictures, pattern};

/// How many frames a source holds: three rounds of the definition's three pictures, enough for
/// the fixtures that test timing.
const FRAMES: usize = 9;

/// The sizes besides [`pattern::WIDTH`] by [`pattern::HEIGHT`], and the formats that get them.
/// The odd size makes the chroma planes round up. The larger one is for encoders that refuse a
/// picture as small as 16 by 8. The two narrow ones have 576 and 577 lines, the two sides of
/// the height that decides which matrix a file without a colour tag is read with. The four wide
/// ones have the widths at which FFmpeg's MXF reader makes up parameter sets for an H.264 stream.
const OTHER_SIZES: &[(u32, u32, &[&str])] = &[
    (
        pattern::ODD_WIDTH,
        pattern::ODD_HEIGHT,
        &["yuv420p", "nv12", "yuv422p10le", "yuva420p"],
    ),
    (
        64,
        32,
        &[
            "yuv420p",
            "yuv420p10le",
            "yuv422p10le",
            "yuv444p",
            "yuv444p10le",
            "rgb24",
        ],
    ),
    (16, 576, &["yuv420p"]),
    (16, 577, &["yuv420p"]),
    (1920, 32, &["yuv420p"]),
    (1440, 32, &["yuv420p"]),
    (1280, 32, &["yuv420p"]),
    (960, 32, &["yuv420p"]),
];

fn write(directory: &Path, format: &RawFormat, width: u32, height: u32) -> std::io::Result<()> {
    let definition = pattern::definition(width, height, format.bit_depth);
    let pictures: Vec<Vec<u16>> = definition
        .frames()
        .expect("the definition is valid")
        .map(|frame| pattern::samples(&frame))
        .collect();
    let bytes: Vec<u8> = (0..FRAMES)
        .flat_map(|index| {
            rawformat::encode(
                format,
                &Picture {
                    width,
                    height,
                    index,
                    samples: &pictures[index % pictures.len()],
                },
            )
        })
        .collect();
    fs::write(
        directory.join(format!("{}-{width}x{height}.raw", format.name)),
        bytes,
    )
}

// Independently forward-generated with the smooth H.273 curve, then quantized once.
// Each column is one colour; every row repeats it. See the fixture README for the inputs.
const CL_10: [[u16; 3]; 16] = [
    [64, 512, 512],
    [940, 512, 512],
    [505, 280, 960],
    [786, 132, 83],
    [247, 960, 403],
    [817, 592, 64],
    [555, 761, 908],
    [914, 64, 539],
    [103, 512, 512],
    [135, 512, 512],
    [143, 512, 512],
    [422, 512, 512],
    [682, 512, 512],
    [823, 512, 512],
    [622, 699, 292],
    [982, 512, 512],
];

const CL_12: [[u16; 3]; 16] = [
    [0, 2048, 2048],
    [4095, 2048, 2048],
    [2060, 986, 4095],
    [3373, 310, 85],
    [856, 4095, 1550],
    [3518, 2413, 1],
    [2297, 3185, 3857],
    [3973, 1, 2171],
    [184, 2048, 2048],
    [332, 2048, 2048],
    [368, 2048, 2048],
    [1674, 2048, 2048],
    [2889, 2048, 2048],
    [3548, 2048, 2048],
    [2611, 2905, 1044],
    [4095, 2048, 2048],
];

fn write_constant_luminance(directory: &Path) -> std::io::Result<()> {
    for (bits, samples) in [(10, CL_10), (12, CL_12)] {
        let mut bytes = Vec::with_capacity(16 * 8 * 3 * 2);
        for plane in 0..3 {
            for _ in 0..8 {
                for sample in samples {
                    bytes.extend_from_slice(&sample[plane].to_le_bytes());
                }
            }
        }
        // Three pictures exercise video reports instead of the still-image refusal.
        fs::write(
            directory.join(format!("bt2020-cl-{bits}-16x8.raw")),
            bytes.repeat(3),
        )?;
    }
    Ok(())
}

/// Writes the streams of field pictures into the directory `field-pictures`, and their names
/// into `names.txt` there, those of H.264 into `h264-names.txt`. `generate.sh` copies the streams
/// these two files list, so a file of an earlier run under another name stays where it is and
/// reaches no fixture.
fn write_field_pictures(directory: &Path) -> std::io::Result<()> {
    let streams = directory.join("field-pictures");
    fs::create_dir_all(&streams)?;
    let mut names = String::new();
    for (name, stream) in field_pictures::fixtures() {
        fs::write(streams.join(format!("{name}.m2v")), stream.bytes())?;
        names.push_str(name);
        names.push('\n');
    }
    fs::write(streams.join("names.txt"), names)?;
    let mut names = String::new();
    for (name, stream) in h264_field_pictures::fixtures() {
        fs::write(streams.join(format!("{name}.h264")), stream.bytes())?;
        names.push_str(name);
        names.push('\n');
    }
    fs::write(streams.join("h264-names.txt"), names)
}

fn main() -> ExitCode {
    let Some(directory) = std::env::args_os().nth(1) else {
        eprintln!("usage: fixture_sources <directory>");
        return ExitCode::from(64);
    };
    let directory = Path::new(&directory);
    let jobs = rawformat::FORMATS
        .iter()
        .map(|format| (format, pattern::WIDTH, pattern::HEIGHT))
        .chain(OTHER_SIZES.iter().flat_map(|&(width, height, names)| {
            names
                .iter()
                .map(move |name| (rawformat::format(name), width, height))
        }));
    for (format, width, height) in jobs {
        if let Err(error) = write(directory, format, width, height) {
            eprintln!("cannot write the {} source: {error}", format.name);
            return ExitCode::FAILURE;
        }
    }
    // The stored comb is identical in every picture. Its two fields form alternating
    // full-height patches only under the explicitly selected spatial-bob presentation.
    let mut field_patch = Vec::with_capacity(25 * 100 * 64 * 3);
    let mut field_stripes = Vec::with_capacity(25 * 100 * 64 * 3);
    for _ in 0..25 {
        for row in 0..64 {
            for column in 0..100 {
                let value = if row % 2 == 0 && (30..70).contains(&column) {
                    255
                } else {
                    0
                };
                field_patch.extend_from_slice(&[value; 3]);
                let stripe = if (column / 5) % 2 == 0 { 255 } else { 0 };
                field_stripes.extend_from_slice(&[stripe; 3]);
            }
        }
    }
    if let Err(error) = fs::write(directory.join("field-patch-rgb24-100x64.raw"), field_patch) {
        eprintln!("cannot write the field-patch source: {error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = fs::write(
        directory.join("field-stripes-rgb24-100x64.raw"),
        field_stripes,
    ) {
        eprintln!("cannot write the field-stripes source: {error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = write_field_pictures(directory) {
        eprintln!(
            "cannot write the streams of field pictures \"{}\": {error}",
            directory.display()
        );
        return ExitCode::FAILURE;
    }
    if let Err(error) = write_constant_luminance(directory) {
        eprintln!(
            "cannot write constant-luminance sources \"{}\": {error}",
            directory.display()
        );
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
