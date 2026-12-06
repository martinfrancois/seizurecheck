//! Invalid motion VLCs in the macroblock layer must stop the public decoder.

use seizurecheck_decode::{DecodeError, Position};

use crate::error_of;

fn invalid_motion_code(name: &str, packet: u64) {
    let (decoded, error) = error_of(name);
    assert_eq!(decoded, 1, "{name}: {error}");
    assert_eq!(
        error,
        DecodeError::Damaged {
            position: Position {
                frame: 1,
                byte: Some(packet)
            },
            message: "Invalid data found when processing input".to_owned(),
        },
        "{name}"
    );
}

#[test]
fn mpeg1_invalid_motion_code_is_damaged() {
    invalid_motion_code("damaged-invalid-motion-code.m1v", 452);
}

#[test]
fn mpeg2_invalid_motion_code_is_damaged() {
    invalid_motion_code("damaged-invalid-motion-code.m2v", 499);
}
