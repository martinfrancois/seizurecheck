//! Pins the decoded frames of every fixture by a digest.
//!
//! The comparisons with rendered frames in the other modules cover the lossless fixtures. The
//! digests cover the rest as well, and they are what shows that a decoder gives the same samples
//! on every platform: a lossy codec leaves the rounding of its inverse transform to the decoder.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

use seizurecheck_core::frame::Pixels;
use seizurecheck_decode::VideoFile;
use sha3::{Digest, Sha3_256};

use crate::{fixture, fixture_names, once};

/// The file with one line per fixture: its digest or the word `refused`, then its name.
fn pinned_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/digests.txt")
}

/// The digests that ARM64 gives where they differ from the pinned file, and the reason: there `FFmpeg`
/// decodes a few pixels at the top of the 10-bit code range as black. Remove an entry when
/// <https://github.com/martinfrancois/seizurecheck/issues/954> is fixed.
const ON_ARM64: [(&str, &str); 2] = [
    (
        "dnxhd-1080-10.mov",
        "e415d1beea847f7e840e060575e9a36c2f93b93dbd678a6ad3b2e283109cf2f0",
    ),
    (
        "dnxhd-1080-10.mxf",
        "06a21c9df51f5fbc1443d8f2484a766266d3a4bedb44b5cbc029c867a4b1a12a",
    ),
];

/// Marks a fixture that must not decode to its end. The tests of refusals say why.
const REFUSED: &str = "refused";

/// The SHA3-256 digest of all frames of a fixture, or [`REFUSED`].
///
/// Per frame it covers the format as its debug text, the timestamp and time base as
/// little-endian integers, and every sample as a little-endian 16-bit integer, plane after
/// plane.
fn digest(name: &str) -> String {
    let Ok(video) = VideoFile::open_with(fixture(name), &once()) else {
        return REFUSED.to_owned();
    };
    let mut hasher = Sha3_256::new();
    for frame in video {
        let Ok(frame) = frame else {
            return REFUSED.to_owned();
        };
        hasher.update(format!("{:?}", frame.format()));
        hasher.update(frame.timestamp().pts.to_le_bytes());
        hasher.update(frame.timestamp().time_base.numerator().to_le_bytes());
        hasher.update(frame.timestamp().time_base.denominator().to_le_bytes());
        let mut buf = Vec::new();
        match frame.pixels() {
            Pixels::PackedRgb(samples) => {
                buf.reserve(samples.len() * 2);
                for sample in samples {
                    buf.extend_from_slice(&sample.to_le_bytes());
                }
                hasher.update(&buf);
            }
            Pixels::PlanarYCbCr { y, cb, cr, .. } => {
                for plane in [y, cb, cr] {
                    buf.clear();
                    buf.reserve(plane.len() * 2);
                    for sample in plane {
                        buf.extend_from_slice(&sample.to_le_bytes());
                    }
                    hasher.update(&buf);
                }
            }
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                for plane in [y, cb, cr] {
                    buf.clear();
                    buf.reserve(plane.len() * 2);
                    for &sample in plane {
                        buf.extend_from_slice(&u16::from(sample).to_le_bytes());
                    }
                    hasher.update(&buf);
                }
            }
        }
    }
    hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").expect("writing to a string cannot fail");
            text
        })
}

/// The digest of every file in the fixture directory, by name.
fn actual() -> BTreeMap<String, String> {
    fixture_names()
        .into_iter()
        .map(|name| {
            let digest = digest(&name);
            (name, digest)
        })
        .collect()
}

fn table(digests: &BTreeMap<String, String>) -> String {
    digests
        .iter()
        .fold(String::new(), |mut text, (name, digest)| {
            writeln!(text, "{digest}  {name}").expect("writing to a string cannot fail");
            text
        })
}

#[test]
fn every_fixture_decodes_to_its_pinned_digest() {
    let mut pinned = fs::read_to_string(pinned_path()).expect("tests/fixtures/digests.txt exists");
    if cfg!(target_arch = "aarch64") {
        for (name, digest) in ON_ARM64 {
            let line = pinned
                .lines()
                .find(|line| line.ends_with(&format!("  {name}")))
                .expect("a pinned digest")
                .to_owned();
            pinned = pinned.replace(&line, &format!("{digest}  {name}"));
        }
    }
    let actual = table(&actual());
    assert!(
        pinned == actual,
        "the decoded frames differ from tests/fixtures/digests.txt. The digests now:\n{actual}"
    );
}

/// Prints the table for `tests/fixtures/digests.txt` after a fixture was added or regenerated:
///
/// ```sh
/// cargo test -p seizurecheck-decode --test decode -- --ignored --nocapture print_digests
/// ```
#[test]
#[ignore = "prints the digest table, it checks nothing"]
fn print_digests() {
    print!("{}", table(&actual()));
}
