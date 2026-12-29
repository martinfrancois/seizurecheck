//! Opens any bytes as a file, as a user's file is opened, and reads its frames, up to
//! [`PIXELS_READ`], and then `VideoFile::notes`.
//! A panic, an abort or a crash fails the target; an error from the decoder is an answer.

#![no_main]

use std::fs;
use std::path::PathBuf;

use libfuzzer_sys::fuzz_target;
use seizurecheck_decode::VideoFile;

/// A file of 340 bytes can hold a large picture that repeats a thousand times. Reading all of it is
/// slow but no fault, and libFuzzer would end every run with it as a hang.
const PIXELS_READ: u64 = 1 << 23;

fuzz_target!(|bytes: &[u8]| {
    // FFmpeg reads files by path, so the bytes go to a file of this process first.
    let path = input_path();
    fs::write(&path, bytes).expect("the input is written");
    if let Ok(mut video) = VideoFile::open(&path) {
        let format = video.info().format;
        let frames = PIXELS_READ.div_ceil(u64::from(format.width) * u64::from(format.height));
        for frame in video
            .by_ref()
            .take(usize::try_from(frames).expect("fits in 64 bits"))
        {
            if frame.is_err() {
                break;
            }
        }
        let _notes = video.notes();
    }
});

/// A file of its own for each process, as cargo-fuzz runs several at once.
fn input_path() -> PathBuf {
    std::env::temp_dir().join(format!("seizurecheck-fuzz-{}", std::process::id()))
}
