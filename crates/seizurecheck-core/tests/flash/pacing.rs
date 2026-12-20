//! The pacing allowances of ITU-R BT.1702-3 and Ofcom. Flashes whose leading
//! edges are far enough apart are acceptable: 360 ms or more at 50 Hz and
//! 334 ms or more at 60 Hz under ITU-R, 9 frames or more under Ofcom. seizurecheck
//! has no test of its own for them, so the count decides. The flashes here
//! last two frames, so their rises and their falls are both that far apart,
//! and the seventh transition comes a second or more after the first. Where
//! only one direction is paced, seven transitions can fall within one second;
//! `lenient_readings.rs` tests that case.

use crate::support::{ALL_FAIL, ALL_PASS, BLACK, Verdicts, Video, WHITE, toggling};

/// Six flashes of two frames each, with leading edges `apart` frames apart.
fn flashes(frame_rate: (u32, u32), apart: usize) -> Verdicts {
    let changes: Vec<usize> = (0..6)
        .flat_map(|flash| [2 + flash * apart, 4 + flash * apart])
        .collect();
    let colours = toggling(BLACK, WHITE, &changes, 6 * apart + 10);
    Video::full_frame(frame_rate, colours).verdicts()
}

#[test]
fn ofcoms_nine_frames_at_25_frames_per_second_pass() {
    // 9 frames are 360 ms.
    assert_eq!(flashes((25, 1), 9), ALL_PASS);
}

#[test]
fn eight_frames_at_25_frames_per_second_fail() {
    // 8 frames are 320 ms: the fourth leading edge is 960 ms after the first.
    assert_eq!(flashes((25, 1), 8), ALL_FAIL);
}

#[test]
fn itu_rs_360_ms_at_50_frames_per_second_pass() {
    assert_eq!(flashes((50, 1), 18), ALL_PASS);
}

#[test]
fn at_50_frames_per_second_the_count_decides_between_16_and_17_frames() {
    // 17 frames are 340 ms: three of them are 1.02 s. 16 frames are 320 ms.
    assert_eq!(flashes((50, 1), 17), ALL_PASS);
    assert_eq!(flashes((50, 1), 16), ALL_FAIL);
}

#[test]
fn itu_rs_334_ms_at_60_frames_per_second_pass() {
    // 21 frames are 350 ms, the first whole number of frames above 334 ms.
    assert_eq!(flashes((60, 1), 21), ALL_PASS);
}

#[test]
fn at_60_frames_per_second_the_count_decides_between_19_and_20_frames() {
    // 20 frames are 333.3 ms: three of them are exactly one second, which is
    // outside the half-open second. 19 frames are 316.7 ms.
    assert_eq!(flashes((60, 1), 20), ALL_PASS);
    assert_eq!(flashes((60, 1), 19), ALL_FAIL);
}

#[test]
fn leading_edges_334_ms_apart_pass_and_333_ms_apart_fail() {
    // At 1,000 frames per second a frame is 1 ms. Three times 334 ms are
    // 1.002 s, three times 333 ms are 0.999 s.
    assert_eq!(flashes((1_000, 1), 334), ALL_PASS);
    assert_eq!(flashes((1_000, 1), 333), ALL_FAIL);
}

#[test]
fn at_30_frames_per_second_the_count_decides_between_9_and_10_frames() {
    // 10 frames are 333.3 ms, 9 frames 300 ms.
    assert_eq!(flashes((30, 1), 10), ALL_PASS);
    assert_eq!(flashes((30, 1), 9), ALL_FAIL);
}

#[test]
fn at_30000_over_1001_frames_per_second_the_count_decides_between_9_and_10_frames() {
    // 10 frames are 333.67 ms, 9 frames 300.3 ms.
    assert_eq!(flashes((30_000, 1_001), 10), ALL_PASS);
    assert_eq!(flashes((30_000, 1_001), 9), ALL_FAIL);
}

#[test]
fn a_flash_8_frames_on_and_1_off_at_25_frames_per_second_passes() {
    // Rises at frames 2, 11, 20 and 29 and falls at frames 10, 19, 28 and
    // 37: both are 9 frames, 360 ms, apart, and the seven changes from frame
    // 10 to frame 37 span 1.08 s.
    let colours = toggling(BLACK, WHITE, &[2, 10, 11, 19, 20, 28, 29, 37], 50);
    assert_eq!(Video::full_frame((25, 1), colours).verdicts(), ALL_PASS);
}
