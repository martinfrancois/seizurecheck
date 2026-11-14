//! Pins the decoded frames of every fixture by a digest.
//!
//! The comparisons with rendered frames in the other modules cover the lossless fixtures. The
//! digests cover the rest as well, and they are what shows that a decoder gives the same samples
//! on every platform: a lossy codec leaves the rounding of its inverse transform to the decoder.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

use psecheck_core::frame::Pixels;
use psecheck_decode::VideoFile;
use sha3::{Digest, Sha3_256};

use crate::{fixture, once};

/// The file with one line per fixture: its digest or the word `refused`, then its name.
fn pinned_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/digests.txt")
}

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
        let planes: Vec<&[u16]> = match frame.pixels() {
            Pixels::PackedRgb(samples) => vec![samples],
            Pixels::PlanarYCbCr { y, cb, cr, .. } => vec![y, cb, cr],
        };
        for plane in planes {
            let bytes: Vec<u8> = plane
                .iter()
                .flat_map(|sample| sample.to_le_bytes())
                .collect();
            hasher.update(bytes);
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
    let directory = fixture("");
    let mut names: Vec<String> = fs::read_dir(&directory)
        .expect("the fixture directory exists")
        .map(|entry| {
            entry
                .expect("the fixture directory can be listed")
                .file_name()
                .into_string()
                .expect("fixture names are UTF-8")
        })
        .collect();
    names.sort();
    names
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
    let pinned = fs::read_to_string(pinned_path()).expect("tests/fixtures/digests.txt exists");
    let actual = table(&actual());
    assert!(
        pinned == actual,
        "the decoded frames differ from tests/fixtures/digests.txt. The digests now:\n{actual}"
    );
}

/// Prints the table for `tests/fixtures/digests.txt` after a fixture was added or regenerated:
///
/// ```sh
/// cargo test -p psecheck-decode --test decode -- --ignored --nocapture print_digests
/// ```
#[test]
#[ignore = "prints the digest table, it checks nothing"]
fn print_digests() {
    print!("{}", table(&actual()));
}
