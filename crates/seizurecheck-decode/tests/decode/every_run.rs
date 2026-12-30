//! The same file ends the same way in every run: the same number of frames, and for a refused
//! file the same error at the same place. Why:
//! `docs/adr/0200-the-decoder-runs-on-one-thread.md`.

use seizurecheck_core::frame::Frame;
use seizurecheck_decode::{DecodeError, Options, Presentation, PresentedVideo};

use crate::{decoded, ending, fixture, fixture_names, once};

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
                     771: part of the picture fails its checksum. ffv1: slice CRC mismatch E54A2011!; ffv1: at 0.080000 seconds"
                        .to_owned()
                )
            )
        );
    }
}

#[test]
fn frame_threaded_decoding_and_replay_seeking_match_single_threaded_decoding() {
    for name in [
        "av1-420-8.mp4",
        "edit-list-starting-and-ending-inside-a-frame.mp4",
        "times-flash-before-a-repeat.mp4",
        "prores-422-10.mov",
        "prores-4444-alpha.mov",
        "prores-bursts-at-120000-over-1001.mov",
        "prores-field-patch-tff.mov",
        "prores-field-patch-two-durations.mov",
    ] {
        let (expected_frames, expected_notes) = decoded(name);
        let mut threaded_options = once();
        threaded_options.decode_threads = 4;
        let mut video = seizurecheck_decode::VideoFile::open_with(fixture(name), &threaded_options)
            .unwrap_or_else(|error| panic!("{name} did not open with 4 threads: {error}"));
        let actual_frames: Vec<_> = video
            .by_ref()
            .collect::<Result<_, _>>()
            .unwrap_or_else(|error| panic!("{name} did not decode with 4 threads: {error}"));
        assert_eq!(actual_frames, expected_frames, "{name} frames differed");
        assert_eq!(video.notes(), expected_notes, "{name} notes differed");

        // Verify seek_replay_to matches sequential PresentedVideo decoding at every non-initial
        // frame (including frame 8 & 9 of times-flash-before-a-repeat.mp4 where two frames share
        // the same media PTS).
        let mut seq =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
                .unwrap_or_else(|error| panic!("{name} sequential presented open failed: {error}"));
        let presented_expected: Vec<_> = seq
            .by_ref()
            .collect::<Result<_, _>>()
            .unwrap_or_else(|error| panic!("{name} sequential presented decode failed: {error}"));
        let mut seeker = PresentedVideo::open_with(
            fixture(name),
            &threaded_options,
            Presentation::StoredPictures,
        )
        .unwrap_or_else(|error| panic!("{name} seeker open failed: {error}"));
        let first_pts = presented_expected[0].timestamp().pts;
        for target_frame in presented_expected.iter().skip(1).rev() {
            if target_frame.timestamp().pts > first_pts {
                let got = seeker.seek_replay_to(target_frame.timestamp());
                assert_eq!(
                    got.as_ref(),
                    Some(target_frame),
                    "{name} seek_replay_to mismatch at {:?}",
                    target_frame.timestamp()
                );
            }
        }

        // A stretch starts with the frame on screen at its time, and the next frames follow.
        for pair in presented_expected.windows(2).skip(1).rev() {
            let [before, target_frame] = pair else {
                unreachable!("two frames")
            };
            let mut between = before.timestamp();
            between.pts += 1;
            if before.timestamp().pts == first_pts || target_frame.timestamp().pts <= between.pts {
                continue;
            }
            assert_eq!(
                seeker.seek_replay_from(between).as_ref(),
                Some(before),
                "{name} seek_replay_from mismatch after {:?}",
                before.timestamp()
            );
            assert_eq!(
                seeker.next().transpose().expect("the next frame").as_ref(),
                Some(target_frame),
                "{name} does not go on after {:?}",
                before.timestamp()
            );
        }
    }
}

#[test]
fn a_replay_goes_on_over_a_theora_packet_without_data() {
    // The second of its three pictures is shown twice, the second time by a packet without data.
    let name = "theora-repeat-between-pictures.ogv";
    let (frames, notes) = decoded(name);
    assert_eq!((frames.len(), notes.packets_without_data), (3, 1));
    let mut video = PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
        .expect("the file opens");
    assert_eq!(
        video.seek_replay_to(frames[1].timestamp()).as_ref(),
        Some(&frames[1])
    );
    let next = video
        .next()
        .transpose()
        .expect("the picture after the repeat");
    assert_eq!(next.as_ref(), Some(&frames[2]));
}

/// What the field model makes of a fixture on `decode_threads` threads: its pictures, and the
/// message of the error that ended them.
fn fields(name: &str, decode_threads: usize) -> (Vec<Frame>, Option<String>) {
    let options = Options {
        decode_threads,
        ..once()
    };
    let video = PresentedVideo::open_with(fixture(name), &options, Presentation::SpatialBobRepeat)
        .unwrap_or_else(|error| panic!("{name} does not open: {error}"));
    let mut pictures = Vec::new();
    for picture in video {
        match picture {
            Ok(picture) => pictures.push(picture),
            Err(error) => return (pictures, Some(error.to_string())),
        }
    }
    (pictures, None)
}

#[test]
fn the_fields_of_prores_are_the_same_on_several_decoder_threads() {
    for name in [
        "prores-field-patch-tff.mov",
        "prores-field-patch-bff.mov",
        "prores-field-patch-two-durations.mov",
    ] {
        assert_eq!(fields(name, 5), fields(name, 1), "{name}");
    }
}
