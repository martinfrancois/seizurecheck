//! Opens any bytes as a file, as a user's file is opened, and reads every frame and then
//! `VideoFile::notes`.
//! A panic, an abort or a crash fails the target; an error from the decoder is an answer.

#![no_main]

use std::fs;
use std::path::PathBuf;

use libfuzzer_sys::fuzz_target;
use seizurecheck_decode::VideoFile;

fuzz_target!(|bytes: &[u8]| {
    // FFmpeg reads files by path, so the bytes go to a file of this process first.
    let path = input_path();
    fs::write(&path, bytes).expect("the input is written");
    if let Ok(mut video) = VideoFile::open(&path) {
        for frame in video.by_ref() {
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
