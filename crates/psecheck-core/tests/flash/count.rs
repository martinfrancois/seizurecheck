//! The count limit: more than three flashes, which are more than six
//! transitions, within any one second.

use crate::support::{ALL_FAIL, ALL_PASS, BLACK, Video, WHITE, toggling};

const THIRTY: (u32, u32) = (30, 1);

#[test]
fn three_flashes_within_a_second_pass() {
    // Six transitions, two frames apart, then nothing for two seconds.
    let colours = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}

#[test]
fn a_seventh_transition_within_the_second_fails() {
    let colours = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_FAIL);
}

#[test]
fn three_flashes_in_every_second_pass_however_long_they_go_on() {
    // A transition every 5 frames is 6 in a second: the seventh comes exactly
    // one second after the first.
    let changes: Vec<usize> = (1..60).map(|transition| transition * 5).collect();
    let colours = toggling(BLACK, WHITE, &changes, 310);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}

#[test]
fn a_still_video_passes() {
    assert_eq!(
        Video::full_frame(THIRTY, vec![WHITE; 90]).verdicts(),
        ALL_PASS
    );
}

#[test]
fn a_pixel_that_starts_bright_counts_like_one_that_starts_dark() {
    let colours = toggling(WHITE, BLACK, &[2, 4, 6, 8, 10, 12, 14], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_FAIL);
    let colours = toggling(WHITE, BLACK, &[2, 4, 6, 8, 10, 12], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}
