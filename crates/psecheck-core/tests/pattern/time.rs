//! The time on screen at every rate of `FRAME_RATES` and at variable frame times: a pattern
//! over 40% of the frame shown one frame short of 0.5 s passes with a warning under ITU-R, Ofcom
//! and NHK/JBA, and shown for the first frame count at or over 0.5 s fails. ISO 9241-391 states
//! the time itself, so it gives no warning.
//!
//! A pattern pixel is on screen once the frame that shows it ends 0.5 s or more after the pixel
//! became one, see the section "Time on screen" of `docs/architecture/pattern-model.md`. The
//! time is the only part of the stationary pattern rule that the frame rate can move. The
//! tests run at 960 x 540, half of 1920 x 1080 each way, where the time on screen is the same
//! on a quarter of the pixels; `shown-14-frames` and `shown-15-frames` of the synthetic set
//! test it at 1920 x 1080.

use psecheck_core::pattern::PatternWarningKind::ShortPattern;
use psecheck_testgen::pattern::Motion;
use psecheck_testgen::{FRAME_RATES, variable_frame_times};

use crate::support::{ALL_FAIL, ALL_PASS, Found, Layered, layer, rect, upright_stripes};

/// Stripes over 484 x 540 pixels, 50.4% of the frame, shown for the first `shown` frames of a
/// video at `fps`, then four black frames.
fn shown_for(fps: [u32; 2], shown: u32) -> Layered {
    Layered {
        fps,
        ..Layered::half_hd(
            shown + 4,
            vec![layer(
                upright_stripes(10, 255, 0),
                rect(50, 0, 484, 540),
                Some(Motion::Flash {
                    on: i64::from(shown),
                    off: 1_000,
                }),
            )],
        )
    }
}

/// A pass with a warning for a short pattern where the rule set's text does not state the time.
fn short() -> Found {
    Found {
        verdicts: ALL_PASS,
        warnings: [
            vec![ShortPattern],
            vec![ShortPattern],
            vec![],
            vec![ShortPattern],
        ],
    }
}

/// A failure of every rule set with no warning: the pattern stayed long enough.
fn failed() -> Found {
    Found {
        verdicts: ALL_FAIL,
        warnings: Default::default(),
    }
}

#[test]
fn a_pattern_shown_for_half_a_second_counts_and_one_frame_less_does_not() {
    for frame_rate in FRAME_RATES {
        let half_second = u32::try_from(frame_rate.half_second).expect("a small count");
        assert_eq!(
            shown_for(frame_rate.array(), half_second - 1).found(),
            short(),
            "{frame_rate:?}"
        );
        assert_eq!(
            shown_for(frame_rate.array(), half_second).found(),
            failed(),
            "{frame_rate:?}"
        );
    }
}

#[test]
fn at_variable_frame_times_a_pattern_shown_until_500_ms_counts_and_until_499_ms_does_not() {
    // The pattern is shown from 0 ms until the frame at `until`, and the frames come 17, 33 and
    // 50 ms apart around that one.
    let shown_until = |until: i64| {
        let times = variable_frame_times(&[until], until + 100);
        let shown = times
            .binary_search(&until)
            .expect("a frame at the end of the pattern");
        let video = shown_for([1_000, 1], u32::try_from(shown).expect("a small count"));
        let frames = u32::try_from(times.len()).expect("a small count");
        Layered { frames, ..video }.found_at_milliseconds(&times)
    };
    assert_eq!(shown_until(499), short());
    assert_eq!(shown_until(500), failed());
}
