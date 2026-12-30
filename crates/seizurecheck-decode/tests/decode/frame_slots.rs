//! The slots of the frame rate that hold no frame.

use seizurecheck_decode::{EmptyFrameSlots, Notes, Rational, VideoFile};

use crate::{fixture, fixture_names, once};

/// The notes of a fixture read to its end, or `None` when it does not open or does not decode
/// to its end.
fn notes(name: &str) -> Option<Notes> {
    let mut video = VideoFile::open_with(fixture(name), &once()).ok()?;
    video.by_ref().collect::<Result<Vec<_>, _>>().ok()?;
    Some(video.notes())
}

/// The empty slots of a fixture that decodes to its end.
fn empty_slots(name: &str) -> Option<EmptyFrameSlots> {
    notes(name)
        .unwrap_or_else(|| panic!("{name} decodes"))
        .empty_frame_slots
}

#[test]
fn a_frame_missing_from_a_constant_rate_leaves_its_slot_empty() {
    // Frames 0 to 8 at 25 frames per second, without frame 5 at 200 ms.
    let empty = empty_slots("h264-missing-frame.mkv").expect("an empty slot");
    assert_eq!(empty.count, 1);
    assert_eq!(
        empty.frame_rate,
        Rational {
            numerator: 25,
            denominator: 1
        }
    );
    let seconds = |timestamp: seizurecheck_core::frame::Timestamp| {
        (
            timestamp.pts * i64::from(timestamp.time_base.numerator()),
            i64::from(timestamp.time_base.denominator()),
        )
    };
    assert_eq!(seconds(empty.first), (200, 1000));
    assert_eq!(empty.first, empty.last);
    let empty = empty_slots("asf-mpeg2-missing-frame.asf").expect("an empty slot");
    assert_eq!(empty.count, 1);
    assert_eq!(seconds(empty.first), (200, 1000));
    assert_eq!(empty.first, empty.last);
    // Picture 12 starts at 6144 ticks of 1/12800 s and lasts 1024, so the slot at 6656 is empty.
    let empty = empty_slots("prores-field-patch-two-durations.mov").expect("an empty slot");
    assert_eq!(empty.count, 1);
    let (ticks, per_second) = seconds(empty.first);
    assert_eq!(ticks * 12_800, 6656 * per_second, "{ticks}/{per_second} s");
    assert_eq!(empty.first, empty.last);
}

#[test]
fn frames_that_step_by_other_lengths_name_no_empty_slot() {
    // 0, 40, 120, 160 and 400 ms: as many steps of two frame durations or more as of one.
    assert_eq!(empty_slots("h264-vfr.mkv"), None);
    // Frames at 0, 67, 100, 133, 183 ms and on, off the grid of the stated 25 frames per second.
    assert_eq!(
        empty_slots("vfr-seventh-transition-1000-ms-after-the-first.mkv"),
        None
    );
}

#[test]
fn only_the_fixtures_with_gaps_in_frame_times_have_empty_slots() {
    let found: Vec<(String, u64)> = fixture_names()
        .into_iter()
        .filter_map(|name| {
            let count = notes(&name)?.empty_frame_slots?.count;
            Some((name, count))
        })
        .collect();
    assert_eq!(
        found,
        [
            ("asf-mpeg2-missing-frame.asf".to_owned(), 1),
            // Cut at both ends, and no packet holds the frame at 136,800 ticks.
            ("cut-at-both-ends.ts".to_owned(), 1),
            ("h264-missing-frame.mkv".to_owned(), 1),
            // FFmpeg drops the three pictures before the join.
            ("hevc-joined-at-a-broken-link.ts".to_owned(), 3),
            // Picture 12 lasts two periods, so the slot after it holds no frame.
            ("prores-field-patch-two-durations.mov".to_owned(), 1),
            // Two HLS segments of 9 frames joined without the one between them.
            ("times-gap-at-a-join.mp4".to_owned(), 9),
            // FFmpeg drops 15 pictures before the join. The file gives a time to its first packet alone, so the
            // others have times that FFmpeg works out, and 8 slots stay empty.
            ("vvc-joined-after-an-end-of-sequence.ts".to_owned(), 8),
            // FFmpeg drops the four pictures before the join.
            (
                "vvc-joined-without-the-pictures-that-wait.mp4".to_owned(),
                4,
            ),
            ("vvc-joined-without-the-pictures-that-wait.ts".to_owned(), 4),
        ]
    );
}
