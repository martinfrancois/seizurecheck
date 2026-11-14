//! The time on screen at the frame rates of film, PAL, NTSC and high frame rate video: a pattern
//! over 40% of the frame shown one frame short of 0.5 s passes with a warning under ITU-R, Ofcom
//! and NHK/JBA, and shown for the first frame count at or over 0.5 s fails. ISO 9241-391 states
//! the time itself, so it gives no warning.
//!
//! A pattern pixel is on screen once the frame that shows it ends 0.5 s or more after the pixel
//! became one, see the section "Time on screen" of `docs/architecture/pattern-model.md`.

use psecheck_core::pattern::PatternWarningKind::ShortPattern;
use psecheck_testgen::pattern::Motion;

use crate::support::{ALL_FAIL, ALL_PASS, Found, Layered, layer, rect, upright_stripes};

/// Stripes over 968 x 1080 pixels, 50.4% of the frame, shown for the first `shown` frames of a
/// video at `fps`, then four black frames.
fn shown_for(fps: [u32; 2], shown: u32) -> Found {
    Layered {
        fps,
        ..Layered::hd(
            shown + 4,
            vec![layer(
                upright_stripes(20, 255, 0),
                rect(100, 0, 968, 1080),
                Some(Motion::Flash {
                    on: i64::from(shown),
                    off: 1_000,
                }),
            )],
        )
    }
    .found()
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
fn at_24_frames_per_second() {
    // 11 frames last 0.458 s, 12 frames exactly 0.5 s.
    assert_eq!(shown_for([24, 1], 11), short());
    assert_eq!(shown_for([24, 1], 12), failed());
}

#[test]
fn at_25_frames_per_second() {
    // 12 frames last 0.48 s, 13 frames 0.52 s.
    assert_eq!(shown_for([25, 1], 12), short());
    assert_eq!(shown_for([25, 1], 13), failed());
}

#[test]
fn at_30000_1001_frames_per_second() {
    // 14 frames last 0.467 s, 15 frames 0.5005 s.
    assert_eq!(shown_for([30_000, 1_001], 14), short());
    assert_eq!(shown_for([30_000, 1_001], 15), failed());
}

#[test]
fn at_50_frames_per_second() {
    // 24 frames last 0.48 s, 25 frames exactly 0.5 s.
    assert_eq!(shown_for([50, 1], 24), short());
    assert_eq!(shown_for([50, 1], 25), failed());
}

#[test]
fn at_60_frames_per_second() {
    // 29 frames last 0.483 s, 30 frames exactly 0.5 s.
    assert_eq!(shown_for([60, 1], 29), short());
    assert_eq!(shown_for([60, 1], 30), failed());
}
