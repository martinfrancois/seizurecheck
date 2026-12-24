//! Every way of analysing real footage gives each rule set the same result.
//!
//! The test reads the files in the directories that `SEIZURECHECK_FOOTAGE` and
//! `SEIZURECHECK_BROADCASTS` name. It is ignored by default, because it analyses each frame with
//! every rule set in more than ten ways. The frames get smaller first, and each part of a video
//! counts as a video of its own, so that the frames of a part fit in memory.

#[path = "../../seizurecheck-core/tests/agreement/ways.rs"]
mod ways;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, thread};

use seizurecheck_core::frame::{Frame, FrameFormat, Pixels};
use seizurecheck_decode::VideoFile;

/// The frames of one part of a video.
const PART: usize = 600;

/// What stays of a frame.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// Columns and rows left out alike, at most 640 columns and a multiple of 64.
    Small,
    /// All columns of at most 48 rows.
    FewRows,
}

/// The samples to keep along one side, as first positions of groups of `group` pixels.
fn kept(pixels: usize, group: usize, stride: usize, limit: usize) -> Vec<usize> {
    (0..pixels / group)
        .step_by(stride)
        .take(limit / group)
        .map(|unit| unit * group)
        .collect()
}

fn plane<T: Copy>(samples: &[T], width: usize, columns: &[usize], rows: &[usize]) -> Vec<T> {
    let line = |&row: &usize| {
        columns
            .iter()
            .map(move |column| samples[row * width + column])
    };
    rows.iter().flat_map(line).collect()
}

/// Each group of `group` pixels in subsampled positions, `shift` halvings of the picture's.
fn positions(groups: &[usize], group: usize, shift: u32) -> Vec<usize> {
    groups
        .iter()
        .flat_map(|&first| (first >> shift)..((first + group) >> shift))
        .collect()
}

/// `frame` in the size of `shape`, or `None` when it is too small for that.
fn thinned(frame: &Frame, shape: Shape) -> Option<Frame> {
    let side = |pixels: u32| usize::try_from(pixels).expect("64 bits");
    let (width, height) = (side(frame.format().width), side(frame.format().height));
    let (stride, limit) = match shape {
        Shape::Small => (width.div_ceil(640).max(1), 640),
        Shape::FewRows => (1, width),
    };
    let columns = kept(width, 4, stride, (width / stride).min(limit) / 64 * 64);
    let rows = match shape {
        Shape::Small => kept(height, 4, stride, height),
        Shape::FewRows => kept(height, 4, (height / 48).max(1), 48),
    };
    if columns.is_empty() || rows.is_empty() {
        return None;
    }
    let (across, down) = (positions(&columns, 4, 0), positions(&rows, 4, 0));
    let format = FrameFormat {
        width: u32::try_from(across.len()).expect("32 bits"),
        height: u32::try_from(down.len()).expect("32 bits"),
        ..*frame.format()
    };
    let pixels = match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            let across: Vec<usize> = across
                .iter()
                .flat_map(|column| column * 3..column * 3 + 3)
                .collect();
            Pixels::PackedRgb(plane(samples, width * 3, &across, &down))
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y,
            cb,
            cr,
        } => {
            let (h, v) = (subsampling.horizontal_shift(), subsampling.vertical_shift());
            let (half, columns) = (width.div_ceil(1 << h), positions(&columns, 4, h));
            let rows = positions(&rows, 4, v);
            Pixels::PlanarYCbCr {
                subsampling: *subsampling,
                y: plane(y, width, &across, &down),
                cb: plane(cb, half, &columns, &rows),
                cr: plane(cr, half, &columns, &rows),
            }
        }
        Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        } => {
            let (h, v) = (subsampling.horizontal_shift(), subsampling.vertical_shift());
            let (half, columns) = (width.div_ceil(1 << h), positions(&columns, 4, h));
            let rows = positions(&rows, 4, v);
            Pixels::PlanarYCbCr8 {
                subsampling: *subsampling,
                y: plane(y, width, &across, &down),
                cb: plane(cb, half, &columns, &rows),
                cr: plane(cr, half, &columns, &rows),
            }
        }
    };
    Some(Frame::new(format, frame.timestamp(), pixels).expect("a frame of the format"))
}

/// Compares one part of a video, once in each shape, and adds what differs to `wrong`.
fn check(name: &str, first: usize, frames: &[Frame], wrong: &Mutex<Vec<String>>) {
    let ranges = [0..frames.len() / 3, frames.len() / 3..frames.len()];
    let shape = [Shape::Small, Shape::FewRows][first / PART % 2];
    let compared = ways::compare(frames, &ranges[usize::from(frames.len() < 3)..]);
    let fails = compared.fails.iter().filter(|&&fail| fail).count();
    let count = frames.len();
    println!("{name}, {shape:?}, {count} frames from {first}: {fails} rule sets fail");
    for difference in compared.differences {
        println!("  DIFFERS {difference}");
        let mut wrong = wrong.lock().expect("the list");
        wrong.push(format!("{name} from {first}: {difference}"));
    }
}

#[test]
#[ignore = "reads the directories of SEIZURECHECK_FOOTAGE and SEIZURECHECK_BROADCASTS, for hours"]
fn every_way_gives_the_same_results_on_real_footage() {
    let mut files: Vec<PathBuf> = ["SEIZURECHECK_FOOTAGE", "SEIZURECHECK_BROADCASTS"]
        .iter()
        .filter_map(env::var_os)
        .flat_map(|directory| fs::read_dir(directory).expect("a directory"))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    assert!(
        !files.is_empty(),
        "neither directory is set or holds a file"
    );
    let next = AtomicUsize::new(0);
    let parts = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = path.file_name().expect("a file").to_string_lossy();
                    let Ok(video) = VideoFile::open(path) else {
                        println!("{name}: no video");
                        continue;
                    };
                    let mut part = Vec::new();
                    let mut first = 0;
                    for frame in video {
                        let Ok(frame) = frame else {
                            println!("{name}: stops at a damaged frame");
                            break;
                        };
                        let shape = [Shape::Small, Shape::FewRows][first / PART % 2];
                        part.extend(thinned(&frame, shape));
                        if part.len() == PART {
                            check(&name, first, &part, &wrong);
                            parts.fetch_add(1, Ordering::Relaxed);
                            first += PART;
                            part.clear();
                        }
                    }
                    if !part.is_empty() {
                        check(&name, first, &part, &wrong);
                        parts.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    let parts = parts.into_inner();
    assert!(parts > 0, "no file holds a video of at least 64 columns");
    let wrong = wrong.into_inner().expect("the list");
    assert!(wrong.is_empty(), "{} differences", wrong.len());
}
