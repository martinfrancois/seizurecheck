//! Legal arithmetic outside the decoder's supported range is not file damage.

use seizurecheck_decode::{DecodeError, Position};

use crate::{decoded, error_of};

#[test]
fn unsupported_coefficients_are_not_read() {
    for name in [
        "not-read-coefficient-saturation.m2v",
        "not-read-idct-arithmetic.m2v",
    ] {
        let (frames, error) = error_of(name);
        assert_eq!(frames, 0, "{name}: {error}");
        assert_eq!(
            error.to_string(),
            "the video uses a feature the decoder does not support at frame 1, at or shortly \
             before the packet at byte 0. Export the video with a different codec. \
             Not yet implemented in FFmpeg, patches welcome"
        );
        assert_eq!(
            error,
            DecodeError::NotRead {
                position: Position {
                    frame: 0,
                    byte: Some(0)
                },
                reason: "Not yet implemented in FFmpeg, patches welcome".to_owned(),
            },
            "{name}"
        );
    }
}

#[test]
fn a_forbidden_coefficient_escape_is_damaged() {
    let (frames, error) = error_of("damaged-coefficient-escape.m2v");
    assert_eq!(frames, 0);
    assert_eq!(
        error,
        DecodeError::Damaged {
            position: Position {
                frame: 0,
                byte: Some(0)
            },
            message: "Invalid data found when processing input".to_owned(),
        }
    );
}

#[test]
fn a_coefficient_at_the_supported_boundary_decodes() {
    let (frames, _) = decoded("mpeg2-coefficient-boundary.m2v");
    assert_eq!(frames.len(), 9);
    assert_eq!(
        (frames[0].format().width, frames[0].format().height),
        (64, 32)
    );
}
