//! Renders every frame of the Trace Center's definitions and compares them with SHA3-256 digests
//! of the frames Trace's own generator makes.
//!
//! Two lists in `data/`, made outside this repository from Trace's generator logic as
//! `data/README.md` describes:
//!
//! - `trace-video-digests.csv`: one digest per video, over every frame. It is the SHA3-256 of the
//!   frames' own SHA3-256 digests, concatenated in frame order. Equal digests mean every platform
//!   tests the same frames.
//! - `trace-frame-digests.csv`: the digest of the first frame of each distinct picture and of the
//!   last frame, so a difference can be traced to a frame.
//!
//! A frame's digest covers its packed R'G'B' bytes, row by row, without padding.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use psecheck_testgen::{Frame, Rational, Samples, TraceMedia};
use sha3::{Digest, Sha3_256};

/// Trace's videos are 1920 x 1080 at 30 frames per second, 8 bit.
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const TIME_BASE: Rational = Rational {
    numerator: 1,
    denominator: 30,
};

#[derive(Default)]
struct Expected {
    frames: usize,
    video: String,
    selected: Vec<(usize, String)>,
}

fn read_rows(file: &str, set: &str) -> Vec<csv::StringRecord> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(file);
    csv::Reader::from_path(&path)
        .expect("the digest list opens")
        .records()
        .map(|record| record.expect("every digest row reads"))
        .filter(|record| &record[0] == set)
        .collect()
}

fn expected_for_set(set: &str) -> BTreeMap<String, Expected> {
    let mut tests: BTreeMap<String, Expected> = BTreeMap::new();
    for record in read_rows("trace-video-digests.csv", set) {
        let entry = tests.entry(record[1].to_owned()).or_default();
        entry.frames = record[2].parse().expect("a frame count");
        record[3].clone_into(&mut entry.video);
    }
    for record in read_rows("trace-frame-digests.csv", set) {
        let entry = tests
            .get_mut(&record[1])
            .unwrap_or_else(|| panic!("{set}/{} has a video digest", &record[1]));
        let frame: usize = record[3].parse().expect("a frame index");
        entry.selected.push((frame, record[4].to_owned()));
    }
    tests
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to a String can't fail");
    }
    text
}

/// The frame's digest. Most frames repeat an earlier picture, so a byte comparison with the
/// pictures seen so far replaces most of the hashing.
fn frame_digest(frame: &Frame, seen: &mut Vec<(Vec<u8>, Vec<u8>)>) -> Vec<u8> {
    let Samples::Eight(bytes) = &frame.samples else {
        panic!("Trace's frames are 8 bit");
    };
    if let Some((_, digest)) = seen.iter().find(|(picture, _)| picture == bytes) {
        return digest.clone();
    }
    let digest = Sha3_256::digest(bytes).to_vec();
    seen.push((bytes.clone(), digest.clone()));
    digest
}

fn check_set(set: &str, definitions: usize) {
    let media = TraceMedia::vendored().expect("the vendored media load");
    let expected = expected_for_set(set);
    assert_eq!(
        expected.len(),
        definitions,
        "{set}: definitions in the list"
    );

    for (name, expected) in &expected {
        let test = media
            .test(set, name)
            .unwrap_or_else(|| panic!("{set}/{name} exists"));
        let definition = media
            .definition(test)
            .unwrap_or_else(|error| panic!("{set}/{name}: {error}"));
        let frames = definition
            .frames()
            .unwrap_or_else(|error| panic!("{set}/{name}: {error}"));
        assert_eq!(frames.len(), expected.frames, "{set}/{name}: frame count");

        let mut seen = Vec::new();
        let mut digests = Vec::new();
        for (index, frame) in frames.enumerate() {
            assert_eq!(
                (frame.width, frame.height, frame.bit_depth),
                (WIDTH, HEIGHT, 8),
                "{set}/{name}: frame {index} format"
            );
            assert_eq!(
                frame.timestamp,
                i64::try_from(index).expect("a small index"),
                "{set}/{name}: frame {index} timestamp"
            );
            assert_eq!(frame.time_base, TIME_BASE, "{set}/{name}: time base");
            digests.push(frame_digest(&frame, &mut seen));
        }

        for (index, digest) in &expected.selected {
            assert_eq!(
                &hex(&digests[*index]),
                digest,
                "{set}/{name}: frame {index} differs from Trace's generator"
            );
        }
        assert_eq!(
            hex(&Sha3_256::digest(digests.concat())),
            expected.video,
            "{set}/{name}: the video differs from Trace's generator"
        );
    }
}

#[test]
fn alternating_01_matches_traces_generator() {
    check_set("30fps_alternating_01", 16);
}

#[test]
fn broadcast_01_matches_traces_generator() {
    check_set("broadcast_30fps_01", 40);
}

#[test]
fn broadcast_combo01_matches_traces_generator() {
    check_set("broadcast_30fps_combo01", 14);
}

#[test]
fn broadcast_inf01_matches_traces_generator() {
    check_set("broadcast_30fps_inf01", 10);
}

#[test]
fn broadcast_inf02_matches_traces_generator() {
    check_set("broadcast_30fps_inf02", 10);
}

#[test]
fn broadcast_red01_matches_traces_generator() {
    check_set("broadcast_30fps_red01", 18);
}

#[test]
fn broadcast_red02_matches_traces_generator() {
    check_set("broadcast_30fps_red02", 30);
}

#[test]
fn scene_0p1rl_matches_traces_generator() {
    check_set("scene_30fps_0p1rl", 12);
}

#[test]
fn trace24_01_matches_traces_generator() {
    check_set("trace24_30fps_01", 54);
}

#[test]
fn trace24_area_combo01_matches_traces_generator() {
    check_set("trace24_30fps_area_combo01", 20);
}

#[test]
fn trace24_combo01_matches_traces_generator() {
    check_set("trace24_30fps_combo01", 14);
}

#[test]
fn trace24_inf01_matches_traces_generator() {
    check_set("trace24_30fps_inf01", 16);
}

#[test]
fn trace24_red01_matches_traces_generator() {
    check_set("trace24_30fps_red01", 18);
}

#[test]
fn trace24_red02_matches_traces_generator() {
    check_set("trace24_30fps_red02", 30);
}

#[test]
fn trace24_sync01_matches_traces_generator() {
    check_set("trace24_30fps_sync01", 8);
}

#[test]
fn wcagc_area01_matches_traces_generator() {
    check_set("wcagc_30fps_area01", 12);
}

#[test]
fn wcagc_area02_matches_traces_generator() {
    check_set("wcagc_30fps_area02", 12);
}

#[test]
fn wcagc_area03_matches_traces_generator() {
    check_set("wcagc_30fps_area03", 12);
}
