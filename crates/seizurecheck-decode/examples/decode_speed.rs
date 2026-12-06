//! Measures how fast a video decodes into frames.
//!
//! ```sh
//! cargo run --release --package seizurecheck-decode --example decode_speed -- <video file>
//! ```
//!
//! It decodes the whole file once and prints the frame count, the time and the frames per
//! second. The numbers of one run are in `docs/adr/0200-the-decoder-runs-on-one-thread.md`.

use std::env;
use std::process::ExitCode;
use std::time::Instant;

use seizurecheck_decode::VideoFile;

fn main() -> ExitCode {
    let Some(path) = env::args_os().nth(1) else {
        eprintln!("usage: decode_speed <video file>");
        return ExitCode::from(64);
    };
    let started = Instant::now();
    let video = match VideoFile::open(&path) {
        Ok(video) => video,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let mut frames: u32 = 0;
    for frame in video {
        if let Err(error) = frame {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
        frames += 1;
    }
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{frames} frames in {seconds:.2} s, {:.1} frames per second",
        f64::from(frames) / seconds
    );
    ExitCode::SUCCESS
}
