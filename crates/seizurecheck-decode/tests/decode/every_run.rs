//! The same file ends the same way in every run: the same number of frames, and for a refused
//! file the same error at the same place. Why:
//! `docs/adr/0200-the-decoder-runs-on-one-thread.md`.

use seizurecheck_decode::DecodeError;

use crate::{ending, fixture_names, once};

/// How many times each fixture is decoded.
const RUNS: usize = 5;

/// How many times the fixture whose damage FFmpeg only logs is decoded.
const DAMAGE_RUNS: usize = 20;

/// How a decoding ended: the frames it gave, and the message of the error that ended it.
fn outcome(name: &str) -> (usize, Option<String>) {
    let (decoded, error) = ending(name, &once());
    (decoded, error.map(|error| error.to_string()))
}

#[test]
fn every_fixture_ends_the_same_way_in_every_run() {
    for name in fixture_names() {
        let first = outcome(&name);
        for _ in 1..RUNS {
            assert_eq!(outcome(&name), first, "{name}");
        }
    }
}

#[test]
fn damage_is_found_at_the_frame_it_is_in() {
    // FFV1 checks a checksum per slice, and the third frame's is wrong.
    assert!(matches!(
        ending("damaged-data-ffv1.mkv", &once()).1,
        Some(DecodeError::Damaged { .. })
    ));
    for _ in 0..DAMAGE_RUNS {
        assert_eq!(
            outcome("damaged-data-ffv1.mkv"),
            (
                2,
                Some(
                    "the file is damaged at frame 3, at or shortly before the packet at byte \
                     771: ffv1: slice CRC mismatch E54A2011!; ffv1: at 0.080000 seconds"
                        .to_owned()
                )
            )
        );
    }
}
