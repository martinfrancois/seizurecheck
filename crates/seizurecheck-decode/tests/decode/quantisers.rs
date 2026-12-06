//! Macroblock quantiser updates must reject zero, as slice updates do.

use seizurecheck_decode::{DecodeError, Position};

use crate::{decoded, error_of};

#[test]
fn zero_macroblock_quantisers_are_damaged() {
    for (name, byte) in [
        ("damaged-zero-quantiser-intra.m2v", 0),
        ("damaged-zero-quantiser-zero-mv.m2v", 55),
        ("damaged-zero-quantiser-motion.m2v", 55),
    ] {
        let (frames, error) = error_of(name);
        assert_eq!(frames, 0, "{name}: {error}");
        assert_eq!(
            error,
            DecodeError::Damaged {
                position: Position {
                    frame: 0,
                    byte: Some(byte)
                },
                message: "Invalid data found when processing input".to_owned(),
            },
            "{name}"
        );
    }
}

#[test]
fn nonzero_macroblock_quantiser_controls_decode() {
    for name in [
        "mpeg2-quantiser-intra.m2v",
        "mpeg2-quantiser-zero-mv.m2v",
        "mpeg2-quantiser-motion.m2v",
    ] {
        let (frames, _) = decoded(name);
        assert_eq!(frames.len(), 3, "{name}");
        assert_eq!(
            (frames[0].format().width, frames[0].format().height),
            (32, 16)
        );
    }
}
