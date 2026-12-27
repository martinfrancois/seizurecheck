//! Measures multi-threaded `ParallelAnalyzer` core throughput on a deterministic 1080p25
//! 8-bit 4:2:0 SDR BT.709 multi-scene film workload (`PlanarYCbCr8`), mirroring the
//! stage mix of a real 1080p feature film: textured colour motion with non-smooth
//! edges (band-persistent batching, dual/single photometry, bit-sliced counters,
//! lazy red-share certification and sampled quantized pattern bounding), a brief
//! active luminance and saturated-red flashing burst, and two separated periodic
//! stripe bursts triggering compact frame maps and parallel pattern replay.
//!
//! ```text
//! cargo run --release -p seizurecheck-core --example film_speed -- "all six" --threads 4
//! ```
//!
//! Options:
//! - a selection name, `"all six"` or `"Ofcom"` (default: both);
//! - `--frames <n>`: frames per run instead of 240 (at least 240);
//! - `--repeat <n>`: repeat count, printing the fastest run;
//! - `--threads <n>`: analysis threads instead of 4 (at least 4 so `ParallelAnalyzer`
//!   takes the bounded + replay fast path).

use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use seizurecheck_core::analysis::{ParallelAnalyzer, ParallelOptions, Verdict};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{OFCOM_ANNEX_1, RULE_SETS, RuleSet};
use seizurecheck_core::viewing_condition::ViewingCondition;
use sha3::{Digest as _, Sha3_256};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const FRAMES_PER_SECOND: u32 = 25;
const DEFAULT_FRAMES: usize = 240;
const MIN_FRAMES: usize = 240;
const MIN_THREADS: usize = 4;
const FIRST_STRIPE_START: usize = 30;
const FIRST_STRIPE_END: usize = 44;
const SECOND_STRIPE_LEN: usize = 4;

/// Deterministic xorshift64 generator for reproducible synthetic scenes.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn byte(&mut self, low: u8, high: u8) -> u8 {
        let span = u64::from(high - low) + 1;
        low + u8::try_from(self.next_u64() % span).expect("offset fits in u8")
    }
}

fn film_format() -> FrameFormat {
    FrameFormat {
        width: WIDTH,
        height: HEIGHT,
        bit_depth: BitDepth::new(8).expect("8-bit"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
            matrix: Matrix::Bt709,
            range: Range::Narrow,
        },
        field_order: FieldOrder::Progressive,
    }
}

fn build_canvases(canvas_w: usize, height: usize) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut smooth_y = vec![0_u8; canvas_w * height];
    for row in 0..height {
        let base_y = 92_usize + (row * 76) / height;
        let row_out = &mut smooth_y[row * canvas_w..(row + 1) * canvas_w];
        for (col, out) in row_out.iter_mut().enumerate() {
            let dx = (col * 28) / canvas_w;
            *out = u8::try_from((base_y + dx).min(210)).expect("luma fits");
        }
    }
    let mut canvas_y = smooth_y.clone();
    // Apply fine natural-style micro-texture (Y in [181, 208], ~51-73 cd/m2, delta ~21-22 cd/m2)
    // across a 160-row horizontal band (10 full 16-row bands): every 16x16 block in that band
    // spans >20 cd/m2 so `scan_q` exercises sampled hitting-set bounding heavily while rare random
    // extreme crossings never form 5-pair regular stripes, certifying cleanly in Pass 1 with zero
    // spurious replay and keeping total runtime fast enough for paired CI benchmarking.
    for row in 320..480 {
        let row_out = &mut canvas_y[row * canvas_w..(row + 1) * canvas_w];
        for pixel in row_out {
            *pixel = 181 + rng.byte(0, 27);
        }
    }
    // Overlay 12 irregular macro objects so Pass 1 also exercises crisp object-boundary motion.
    for obj in 0..12_usize {
        let ox = usize::from(rng.byte(0, 175)) * 16;
        let oy = usize::from(rng.byte(0, 56)) * 16;
        let ow = 80 + usize::from(rng.byte(0, 180));
        let oh = 60 + usize::from(rng.byte(0, 160));
        let level = if obj.is_multiple_of(2) {
            rng.byte(185, 224)
        } else {
            rng.byte(28, 72)
        };
        for row in oy..(oy + oh).min(height) {
            let start = row * canvas_w + ox.min(canvas_w);
            let end = row * canvas_w + (ox + ow).min(canvas_w);
            canvas_y[start..end].fill(level);
        }
    }

    // Warm natural chroma canvas (skin/wood/earth tones: elevated Cr without saturated red)
    // so red-share work is genuinely exercised when `LazyRedShare` is bypassed.
    let ch = height / 2;
    let chroma_canvas_w = canvas_w / 2;
    let mut blue_canvas = vec![128_u8; chroma_canvas_w * ch];
    let mut red_canvas = vec![128_u8; chroma_canvas_w * ch];
    for crow in 0..ch {
        let u = 110_u8 + u8::try_from((crow * 22) / ch).expect("fits");
        let v = 132_u8 + u8::try_from((crow * 26) / ch).expect("fits");
        blue_canvas[crow * chroma_canvas_w..(crow + 1) * chroma_canvas_w].fill(u);
        red_canvas[crow * chroma_canvas_w..(crow + 1) * chroma_canvas_w].fill(v);
    }
    (smooth_y, canvas_y, blue_canvas, red_canvas)
}

/// Builds a 1080p25 `PlanarYCbCr8` multi-scene sequence calibrated to a feature film's
/// stage balance:
/// - Opening fade (`0..30`) + Stripe burst 1 (`30..44`, 14 frames > 0.5 s): first independent
///   periodic stripe stretch requiring replay.
/// - Main pan (`44..count-72`): natural textured colour motion (panning smooth gradient with a
///   160-row edge-rich micro-textured band, irregular macro objects, subtle exposure oscillation
///   and warm non-red chroma) exercising `offer_all6_batch`/`offer_batch`, dual/single photometry,
///   `BitSlicedBand`/`HeadSlot`, `LazyRedShare`, overlapped `p1b`, and `scan_q` sampled
///   hitting-set bounding without triggering spurious replay.
/// - Active flash/red burst (`count-72..count-56`): 16 frames of luminance and saturated-red
///   flashing regions exercising dense counting, full red-share and WCAG/Trace windows.
/// - Clean uniform fade (`count-56..count-4`): 52 non-repeating edge-free frames (`>= 48`
///   `known_empty` frames) establishing a clean `PatternReplayLedger` restart checkpoint so Stripe
///   burst 2 forms a second independent replay stretch.
/// - Stripe burst 2 (`count-4..count`): second independent periodic stripe stretch so
///   `replay_parallel` schedules multiple concurrent stretches (ADR 0404).
fn build_film_frames(count: usize) -> Vec<Frame> {
    let format = film_format();
    let time_base = TimeBase::new(1, FRAMES_PER_SECOND).expect("25 fps");
    let width = usize::try_from(WIDTH).expect("width fits");
    let height = usize::try_from(HEIGHT).expect("height fits");
    let cw = width / 2;
    let ch = height / 2;

    let first_stripe_start = FIRST_STRIPE_START;
    let first_stripe_end = FIRST_STRIPE_END;
    let active_start = count - 72;
    let clean_fade_start = count - 56;
    let stripe_start = count - SECOND_STRIPE_LEN;
    let canvas_w = width + 1024;
    let (smooth_y, canvas_y, blue_canvas, red_canvas) = build_canvases(canvas_w, height);

    let mut frames = Vec::with_capacity(count);
    for idx in 0..count {
        let mut y = vec![0_u8; width * height];
        let mut cb = vec![128_u8; cw * ch];
        let mut cr = vec![128_u8; cw * ch];

        if idx >= stripe_start || (idx >= first_stripe_start && idx < first_stripe_end) {
            fill_stripe_burst(&mut y, &mut cb, &mut cr, width, height, idx);
        } else if idx >= clean_fade_start || idx < first_stripe_start {
            // Non-repeating uniform fade with warm non-red chroma (zero spatial edges ->
            // `known_empty` presence in `PatternReplayLedger`, enabling gap splitting).
            let step = if idx >= clean_fade_start {
                idx - clean_fade_start
            } else {
                idx
            };
            let level = u8::try_from((48 + step * 3).min(220)).expect("fade luma fits");
            y.fill(level);
            cb.fill(120);
            cr.fill(136);
        } else if idx >= active_start {
            fill_active_burst(
                &mut y,
                &mut cb,
                &mut cr,
                width,
                height,
                &smooth_y,
                &blue_canvas,
                &red_canvas,
                canvas_w,
                idx,
            );
        } else {
            fill_textured_pan(
                &mut y,
                &mut cb,
                &mut cr,
                width,
                height,
                &canvas_y,
                &blue_canvas,
                &red_canvas,
                canvas_w,
                idx,
            );
        }

        let timestamp = Timestamp {
            pts: i64::try_from(idx).expect("pts fits"),
            time_base,
        };
        let frame = Frame::new(
            format,
            timestamp,
            Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y,
                cb,
                cr,
            },
        )
        .expect("valid 1080p PlanarYCbCr8 frame");
        frames.push(frame);
    }
    frames
}

#[expect(
    clippy::too_many_arguments,
    reason = "synthetic textured pan benchmark scene builder"
)]
fn fill_textured_pan(
    y: &mut [u8],
    cb: &mut [u8],
    cr: &mut [u8],
    width: usize,
    height: usize,
    canvas_y: &[u8],
    blue_canvas: &[u8],
    red_canvas: &[u8],
    canvas_w: usize,
    frame_idx: usize,
) {
    let shift = (frame_idx * 4) % (canvas_w - width);
    let cshift = shift / 2;
    let cw = width / 2;
    let ch = height / 2;
    let chroma_canvas_w = canvas_w / 2;
    // Slight per-frame brightness oscillation (camera exposure/grain) so consecutive frames
    // differ naturally across the whole picture without triggering full-frame flashes.
    let even = frame_idx.is_multiple_of(2);

    for row in 0..height {
        let src = &canvas_y[row * canvas_w + shift..row * canvas_w + shift + width];
        let dst = &mut y[row * width..(row + 1) * width];
        for (out, &sample) in dst.iter_mut().zip(src) {
            *out = if even {
                sample.saturating_add(2).min(235)
            } else {
                sample.saturating_sub(2).max(16)
            };
        }
    }
    for crow in 0..ch {
        let blue_src =
            &blue_canvas[crow * chroma_canvas_w + cshift..crow * chroma_canvas_w + cshift + cw];
        let red_src =
            &red_canvas[crow * chroma_canvas_w + cshift..crow * chroma_canvas_w + cshift + cw];
        cb[crow * cw..(crow + 1) * cw].copy_from_slice(blue_src);
        cr[crow * cw..(crow + 1) * cw].copy_from_slice(red_src);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "synthetic active flash and red burst scene builder"
)]
fn fill_active_burst(
    y: &mut [u8],
    cb: &mut [u8],
    cr: &mut [u8],
    width: usize,
    height: usize,
    canvas_y: &[u8],
    blue_canvas: &[u8],
    red_canvas: &[u8],
    canvas_w: usize,
    frame_idx: usize,
) {
    fill_textured_pan(
        y,
        cb,
        cr,
        width,
        height,
        canvas_y,
        blue_canvas,
        red_canvas,
        canvas_w,
        frame_idx,
    );
    // Top-left 30% flashes black/white (fails all six rule sets); top-right 12% flashes
    // saturated red (fails windowed WCAG/Trace while keeping whole-frame red below 25% so
    // `LazyRedShare` certifies whole-frame cohorts cleanly on Pass 1).
    let flash_w = (width * 60) / 100;
    let flash_h = height / 2;
    let red_x0 = flash_w;
    let red_x1 = (width * 84) / 100;
    let cw = width / 2;
    let flash_chroma_w = flash_w / 2;
    let red_chroma_x0 = red_x0 / 2;
    let red_chroma_x1 = red_x1 / 2;
    let flash_chroma_h = flash_h / 2;
    let even = frame_idx.is_multiple_of(2);
    let flash_y = if even { 16_u8 } else { 235_u8 };
    // BT.709 narrow-range saturated red primary: Y=63, Cb=102, Cr=240.
    let (red_y, red_u, red_v) = if even {
        (16_u8, 128_u8, 128_u8)
    } else {
        (63_u8, 102_u8, 240_u8)
    };

    for row in 0..flash_h {
        let row_out = &mut y[row * width..(row + 1) * width];
        row_out[..flash_w].fill(flash_y);
        row_out[red_x0..red_x1].fill(red_y);
    }
    for crow in 0..flash_chroma_h {
        let blue_row = &mut cb[crow * cw..(crow + 1) * cw];
        let red_row = &mut cr[crow * cw..(crow + 1) * cw];
        blue_row[..flash_chroma_w].fill(128);
        red_row[..flash_chroma_w].fill(128);
        blue_row[red_chroma_x0..red_chroma_x1].fill(red_u);
        red_row[red_chroma_x0..red_chroma_x1].fill(red_v);
    }
}

fn fill_stripe_burst(
    y: &mut [u8],
    cb: &mut [u8],
    cr: &mut [u8],
    width: usize,
    height: usize,
    frame_idx: usize,
) {
    let phase = (frame_idx * 2) % 20;
    // 32% of frame height: exceeds the 25% area threshold to trigger compact maps and pattern
    // replay while keeping replay at ~15-25% of total runtime (matching feature-film proportions).
    let stripe_rows = (height * 32) / 100;
    for row in 0..height {
        let row_out = &mut y[row * width..(row + 1) * width];
        if row < stripe_rows {
            for (col, out) in row_out.iter_mut().enumerate() {
                *out = if (col + phase) % 20 < 10 { 235 } else { 16 };
            }
        } else {
            row_out.fill(96);
        }
    }
    cb.fill(132);
    cr.fill(124);
}

fn hex_digest(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Deterministic SHA3-256 digest over all generated input frames so paired benchmark runs verify
/// byte-identical inputs outside the timed section.
fn input_digest(frames: &[Frame]) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update((frames.len() as u64).to_le_bytes());
    for frame in frames {
        let format = frame.format();
        hasher.update(format.width.to_le_bytes());
        hasher.update(format.height.to_le_bytes());
        hasher.update(frame.timestamp().pts.to_le_bytes());
        if let Pixels::PlanarYCbCr8 { y, cb, cr, .. } = frame.pixels() {
            hasher.update(y);
            hasher.update(cb);
            hasher.update(cr);
        }
    }
    hex_digest(&hasher.finalize())
}

#[derive(Clone, Debug)]
struct ReplayRequest {
    first: u64,
    last: u64,
    supplied_positions: Vec<u64>,
}

struct Measured {
    spent: Duration,
    pass1: Duration,
    replay: Duration,
    failed: usize,
    replay_requests: Vec<ReplayRequest>,
    supplied_frames: usize,
    peak_memory_kb: Option<u64>,
}

/// Resets the process's peak resident set size (`VmHWM`) on Linux 4.0+ so each run measures its
/// own peak memory rather than carrying over an earlier run's high-water mark.
fn reset_peak_memory() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

/// Returns the process's peak resident set size (`VmHWM`) in KiB on Linux, or `None` elsewhere.
fn peak_memory_kb() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                let value = line.strip_prefix("VmHWM:")?.trim();
                value.strip_suffix("kB")?.trim().parse::<u64>().ok()
            })
        })
}

fn run_replay(
    analyzer: &mut ParallelAnalyzer,
    frames: &[Frame],
    threads: NonZeroUsize,
) -> (Vec<ReplayRequest>, usize) {
    analyzer.allow_retry();
    let replay_requests = Mutex::new(Vec::new());
    // As many as the command takes from 8 threads on. With fewer it replays without workers, and
    // this example still uses 2.
    let replay_workers = (threads.get() / 6).clamp(2, 3);
    let _ = analyzer.release_pass1_buffers_if_ready();
    let handled = analyzer.replay_parallel(
        None,
        replay_workers,
        || (),
        |(), first, last, _first_ts, needed, emit| {
            let mut supplied_positions = Vec::new();
            for pos in first..=last {
                let index = usize::try_from(pos).expect("position fits");
                let frame = if needed(pos) {
                    supplied_positions.push(pos);
                    Some(frames[index].clone())
                } else {
                    None
                };
                if !emit(pos, frame) {
                    break;
                }
            }
            replay_requests
                .lock()
                .expect("requests lock not poisoned")
                .push(ReplayRequest {
                    first,
                    last,
                    supplied_positions,
                });
        },
    );
    assert!(
        handled,
        "film_speed must execute replay_parallel rather than falling back to sequential replay"
    );
    let requests = replay_requests
        .into_inner()
        .expect("requests lock not poisoned");
    let total_supplied = requests
        .iter()
        .map(|req| req.supplied_positions.len())
        .sum();
    (requests, total_supplied)
}

fn ranges_overlap(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

fn supplies_within(req: &ReplayRequest, burst: (u64, u64)) -> bool {
    req.supplied_positions
        .iter()
        .any(|&pos| pos >= burst.0 && pos <= burst.1)
}

/// Verifies two disjoint replay requests each supply at least one frame inside their respective
/// stripe burst without overlapping the other burst.
fn has_independent_burst_replay(
    requests: &[ReplayRequest],
    burst1: (u64, u64),
    burst2: (u64, u64),
) -> bool {
    requests.iter().any(|r1| {
        let range1 = (r1.first, r1.last);
        supplies_within(r1, burst1)
            && !ranges_overlap(range1, burst2)
            && requests.iter().any(|r2| {
                let range2 = (r2.first, r2.last);
                supplies_within(r2, burst2)
                    && !ranges_overlap(range2, burst1)
                    && !ranges_overlap(range1, range2)
            })
    })
}

fn run(frames: &[Frame], rule_sets: &[RuleSet], threads: NonZeroUsize) -> Measured {
    let format = *frames[0].format();
    let timestamps: Vec<Option<Timestamp>> = (0..frames.len())
        .map(|i| frames.get(i + 1).map(Frame::timestamp))
        .collect();
    // Clone input frames outside the timed section so measurement covers analysis and replay alone.
    let feed_frames: Vec<Frame> = frames.to_vec();
    reset_peak_memory();

    let start = Instant::now();
    let options = ParallelOptions {
        threads,
        pattern_bounds: true,
        queue_capacity: 128,
        ..ParallelOptions::default()
    };
    let mut analyzer =
        ParallelAnalyzer::with_options(rule_sets, ViewingCondition::Default, format, options)
            .expect("valid parallel analyzer");

    analyzer.release_flash_on_feed_end();
    analyzer
        .feed(|offer| {
            for (frame, next) in feed_frames.into_iter().zip(timestamps.iter().copied()) {
                offer(frame, next).expect("frames in order");
            }
        })
        .expect("feed completes");
    let pass1 = start.elapsed();

    let replay_start = Instant::now();
    let (replay_requests, supplied_frames) = run_replay(&mut analyzer, frames, threads);
    let analysis = analyzer
        .finish(None)
        .expect("finish succeeds")
        .expect("analysis resolved after replay");
    let replay = replay_start.elapsed();
    let spent = start.elapsed();

    let failed = analysis
        .results
        .iter()
        .filter(|result| result.verdict == Verdict::Fail)
        .count();
    assert!(
        failed > 0,
        "film_speed must exercise active failing scenes, got 0 failures"
    );
    // Derive burst bounds from the frame count and require two disjoint replay requests that each
    // independently supply frames for their respective stripe burst.
    let burst1 = (
        u64::try_from(FIRST_STRIPE_START).expect("burst1 start fits"),
        u64::try_from(FIRST_STRIPE_END - 1).expect("burst1 end fits"),
    );
    let burst2 = (
        u64::try_from(frames.len() - SECOND_STRIPE_LEN).expect("burst2 start fits"),
        u64::try_from(frames.len() - 1).expect("burst2 end fits"),
    );
    let has_disjoint_pair = has_independent_burst_replay(&replay_requests, burst1, burst2);
    assert!(
        has_disjoint_pair,
        "film_speed must replay disjoint stretches supplying frames inside burst1 {burst1:?} and \
         burst2 {burst2:?}, got requests {replay_requests:?}"
    );
    let peak_memory_kb = peak_memory_kb();
    Measured {
        spent,
        pass1,
        replay,
        failed,
        replay_requests,
        supplied_frames,
        peak_memory_kb,
    }
}

struct Options {
    selections: Vec<String>,
    frames: usize,
    repeat: usize,
    threads: NonZeroUsize,
}

fn options() -> Options {
    let mut options = Options {
        selections: Vec::new(),
        frames: DEFAULT_FRAMES,
        repeat: 1,
        threads: NonZeroUsize::new(MIN_THREADS).expect("4 threads"),
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = |name: &str| {
            arguments
                .next()
                .unwrap_or_else(|| panic!("{name} needs a value"))
        };
        let number = |name: &str, text: String| -> usize {
            text.parse()
                .unwrap_or_else(|_| panic!("{name} takes a whole number, not {text}"))
        };
        match argument.as_str() {
            "--frames" => options.frames = number("--frames", value("--frames")).max(MIN_FRAMES),
            "--repeat" => options.repeat = number("--repeat", value("--repeat")).max(1),
            "--threads" => {
                let count = number("--threads", value("--threads")).max(MIN_THREADS);
                options.threads = NonZeroUsize::new(count).expect("threads >= 4");
            }
            other if other.starts_with("--") => panic!("there is no option {other}"),
            _ => options.selections.push(argument),
        }
    }
    options
}

fn main() {
    let options = options();
    let selections: [(&str, &[RuleSet]); 2] =
        [("all six", &RULE_SETS), ("Ofcom", &[OFCOM_ANNEX_1])];
    let known: Vec<&str> = selections.iter().map(|(name, _)| *name).collect();
    for chosen in &options.selections {
        assert!(
            known.contains(&chosen.as_str()),
            "there is no selection {chosen:?}; expected one of {known:?}"
        );
    }

    let frames = build_film_frames(options.frames);
    let digest = input_digest(&frames);
    let frame_count = u32::try_from(options.frames).expect("frame count fits in u32");

    for (name, rule_sets) in selections {
        if !options.selections.is_empty() && !options.selections.iter().any(|s| s == name) {
            continue;
        }
        let fastest = (0..options.repeat)
            .map(|_| run(&frames, rule_sets, options.threads))
            .min_by_key(|measured| measured.spent)
            .expect("at least one run");
        let per_frame_ms = (fastest.spent / frame_count).as_secs_f64() * 1_000.0;
        let peak_suffix = fastest
            .peak_memory_kb
            .map_or_else(String::new, |kb| format!(", peak memory {kb} kB"));
        println!(
            "1080p25 film, {name}: {per_frame_ms:.2} ms per frame, {:.1} frames per second, \
             {} failed, {} replay stretches ({} supplied frames, pass1 {:.0} ms, replay {:.0} ms)\
             {peak_suffix}, input {digest}",
            1_000.0 / per_frame_ms,
            fastest.failed,
            fastest.replay_requests.len(),
            fastest.supplied_frames,
            fastest.pass1.as_secs_f64() * 1_000.0,
            fastest.replay.as_secs_f64() * 1_000.0
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{ReplayRequest, has_independent_burst_replay};

    #[test]
    fn independent_burst_replay_requires_disjoint_requests_supplying_frames_inside_each_burst() {
        let burst1 = (30, 43);
        let burst2 = (236, 239);

        let valid = [
            ReplayRequest {
                first: 28,
                last: 44,
                supplied_positions: vec![29, 30, 31],
            },
            ReplayRequest {
                first: 234,
                last: 239,
                supplied_positions: vec![236, 237],
            },
        ];
        assert!(has_independent_burst_replay(&valid, burst1, burst2));

        // Requests covering both bursts but supplying only pre-burst frames (29 and 235) fail.
        let outside_burst = [
            ReplayRequest {
                first: 29,
                last: 43,
                supplied_positions: vec![29],
            },
            ReplayRequest {
                first: 235,
                last: 239,
                supplied_positions: vec![235],
            },
        ];
        assert!(!has_independent_burst_replay(
            &outside_burst,
            burst1,
            burst2
        ));

        // Overlapping requests fail even when they supply frames inside both bursts.
        let overlapping = [
            ReplayRequest {
                first: 30,
                last: 150,
                supplied_positions: vec![30],
            },
            ReplayRequest {
                first: 100,
                last: 239,
                supplied_positions: vec![236],
            },
        ];
        assert!(!has_independent_burst_replay(&overlapping, burst1, burst2));
    }
}
