//! The digests that pin rendered frames, shared by the tests of this crate.

use std::fmt::Write;

use sha3::{Digest, Sha3_256};

/// `bytes` in lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("writing to a String can't fail");
        text
    })
}

/// A video's digest as the digest lists give it: the SHA3-256 digest of the SHA3-256 digests of
/// its frames, in order.
pub fn video_digest(frame_digests: &[Vec<u8>]) -> String {
    hex(&Sha3_256::digest(frame_digests.concat()))
}
