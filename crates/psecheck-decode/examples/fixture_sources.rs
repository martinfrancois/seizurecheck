//! Writes the raw files that `tests/fixtures/generate.sh` encodes into the decoder fixtures.
//!
//! ```sh
//! cargo run -p psecheck-decode --example fixture_sources -- <directory>
//! ```
//!
//! Each file is `<pixel format>-<width>x<height>.raw` and holds the frames of the test
//! definition in `tests/support/pattern.rs`, in the layout `tests/support/rawformat.rs` gives
//! for that pixel format. The tests render the same definition again and compare.

#[path = "../tests/support/mod.rs"]
#[expect(
    dead_code,
    reason = "the example uses a part of the code it shares with the tests"
)]
mod support;

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use support::pattern;
use support::rawformat::{self, Picture, RawFormat};

/// How many frames a source holds: three rounds of the definition's three pictures, enough for
/// the fixtures that test timing.
const FRAMES: usize = 9;

/// The sizes besides [`pattern::WIDTH`] by [`pattern::HEIGHT`], and the formats that get them.
/// The odd size makes the chroma planes round up. The larger one is for encoders that refuse a
/// picture as small as 16 by 8. The two narrow ones have 576 and 577 lines, the two sides of
/// the height that decides which matrix a file without a colour tag is read with.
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
    ExitCode::SUCCESS
}
