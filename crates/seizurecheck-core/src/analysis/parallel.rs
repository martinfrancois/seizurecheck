//! Independent rule sets consume the same ordered frames. A pattern worker either certifies
//! every measured frame or asks the caller for a full replay using the detailed detector.
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

use super::marking::FlashFailures;
use super::replay::WindowEnd;
use super::{
    Analysis, AnalysisError, Analyzer, AnalyzerOptions, FrameTime, MeasurementPass, Offered,
    SharedPatternScans,
};
use crate::frame::{Frame, FrameFormat, Pixels, Timestamp};
use crate::rule_set::{Interval, RuleSet, RuleSetId};
use crate::time_range::{Margins, TimeRange};
use crate::viewing_condition::ViewingCondition;

const QUEUE: usize = 16;
const QUEUE_LARGE: usize = 128;
const RECENT: usize = 32;
type FrameJob = (Arc<Frame>, Option<Timestamp>);

const FP_P0: u64 = 0xA076_1D64_78BD_642F;
const FP_P1: u64 = 0xE703_7ED1_A0B4_28DB;
const FP_P2: u64 = 0x8EBC_6AF0_9C88_C6E3;

#[inline]
fn new_replay_key() -> [u64; 2] {
    let rs = RandomState::new();
    [rs.hash_one(FP_P0), rs.hash_one(FP_P1)]
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "wymix intentionally XOR-folds the low and high 64-bit halves of the 128-bit product"
)]
fn wymix(a: u64, b: u64) -> u64 {
    let r = u128::from(a).wrapping_mul(u128::from(b));
    (r as u64) ^ ((r >> 64) as u64)
}

#[inline]
fn mix_u8_slice(mut s0: u64, mut s1: u64, data: &[u8]) -> (u64, u64) {
    s0 = wymix(s0 ^ (data.len() as u64), FP_P0);
    let (chunks, rem) = data.as_chunks::<16>();
    for c in chunks {
        let w0 = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        let w1 = u64::from_le_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
        s0 = wymix(s0 ^ w0, FP_P1);
        s1 = wymix(s1 ^ w1, FP_P2);
    }
    if !rem.is_empty() {
        let mut tail = [0_u8; 16];
        tail[..rem.len()].copy_from_slice(rem);
        let w0 = u64::from_le_bytes([
            tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6], tail[7],
        ]);
        let w1 = u64::from_le_bytes([
            tail[8], tail[9], tail[10], tail[11], tail[12], tail[13], tail[14], tail[15],
        ]);
        s0 = wymix(s0 ^ w0, FP_P1);
        s1 = wymix(s1 ^ w1, FP_P2);
    }
    (s0, s1)
}

#[inline]
fn mix_u16_slice(mut s0: u64, mut s1: u64, data: &[u16]) -> (u64, u64) {
    s0 = wymix(s0 ^ (data.len() as u64), FP_P0);
    let (chunks, rem) = data.as_chunks::<8>();
    for c in chunks {
        let w0 = u64::from(c[0])
            | (u64::from(c[1]) << 16)
            | (u64::from(c[2]) << 32)
            | (u64::from(c[3]) << 48);
        let w1 = u64::from(c[4])
            | (u64::from(c[5]) << 16)
            | (u64::from(c[6]) << 32)
            | (u64::from(c[7]) << 48);
        s0 = wymix(s0 ^ w0, FP_P1);
        s1 = wymix(s1 ^ w1, FP_P2);
    }
    if !rem.is_empty() {
        let mut w0 = 0_u64;
        let mut w1 = 0_u64;
        for (i, &v) in rem.iter().enumerate() {
            if i < 4 {
                w0 |= u64::from(v) << (i * 16);
            } else {
                w1 |= u64::from(v) << ((i - 4) * 16);
            }
        }
        s0 = wymix(s0 ^ w0, FP_P1);
        s1 = wymix(s1 ^ w1, FP_P2);
    }
    (s0, s1)
}

#[inline]
fn subsampling_tag(sub: crate::frame::ChromaSubsampling) -> u64 {
    match sub {
        crate::frame::ChromaSubsampling::Cs444 => 1,
        crate::frame::ChromaSubsampling::Cs422 => 2,
        crate::frame::ChromaSubsampling::Cs420 => 3,
        crate::frame::ChromaSubsampling::Cs411 => 4,
        crate::frame::ChromaSubsampling::Cs410 => 5,
        crate::frame::ChromaSubsampling::Cs440 => 6,
    }
}

fn fingerprint_frame(key: [u64; 2], frame: &Frame) -> u64 {
    let (mut s0, mut s1) = (key[0], key[1]);
    let Timestamp { pts, time_base } = frame.timestamp();
    let tb = (u64::from(time_base.numerator()) << 32) | u64::from(time_base.denominator());
    s0 = wymix(s0 ^ pts.cast_unsigned(), FP_P1);
    s1 = wymix(s1 ^ tb, FP_P2);

    let FrameFormat {
        width,
        height,
        bit_depth,
        colour:
            crate::colour::ColourDescription {
                primaries,
                transfer,
                matrix,
                range,
            },
        field_order,
    } = *frame.format();
    let dims = (u64::from(width) << 32) | u64::from(height);
    let primaries_tag = match primaries {
        crate::colour::Primaries::Bt709 => 1_u64,
        crate::colour::Primaries::Bt601Line525 => 2,
        crate::colour::Primaries::Bt601Line625 => 3,
        crate::colour::Primaries::Bt2020 => 4,
        crate::colour::Primaries::P3D65 => 5,
        crate::colour::Primaries::P3Cinema => 6,
    };
    let transfer_tag = match transfer {
        crate::colour::Transfer::Srgb => 1_u64,
        crate::colour::Transfer::SdrVideo => 2,
        crate::colour::Transfer::Gamma22 => 3,
        crate::colour::Transfer::Pq => 4,
        crate::colour::Transfer::Hlg => 5,
        crate::colour::Transfer::Gamma28 => 6,
        crate::colour::Transfer::PngGamma(_) => 7,
    };
    let gamma_bits = match transfer {
        crate::colour::Transfer::PngGamma(gamma) => u64::from(gamma.scaled()),
        _ => 0,
    };
    let matrix_tag = match matrix {
        crate::colour::Matrix::Identity => 1_u64,
        crate::colour::Matrix::Ycgco => 2,
        crate::colour::Matrix::Fcc => 3,
        crate::colour::Matrix::Bt601 => 4,
        crate::colour::Matrix::Bt709 => 5,
        crate::colour::Matrix::Bt2020NonConstant => 6,
        crate::colour::Matrix::Bt2020Constant => 7,
    };
    let range_tag = match range {
        crate::colour::Range::Narrow => 1_u64,
        crate::colour::Range::Full => 2,
    };
    let field_tag = match field_order {
        crate::frame::FieldOrder::Progressive => 1_u64,
        crate::frame::FieldOrder::TopFieldFirst => 2,
        crate::frame::FieldOrder::BottomFieldFirst => 3,
    };
    let fmt_bits = u64::from(bit_depth.bits())
        | (primaries_tag << 8)
        | (transfer_tag << 16)
        | (matrix_tag << 24)
        | (range_tag << 32)
        | (field_tag << 40);
    s0 = wymix(s0 ^ dims, FP_P1);
    s1 = wymix(s1 ^ fmt_bits, FP_P2);
    if gamma_bits != 0 {
        s0 = wymix(s0 ^ gamma_bits, FP_P2);
    }

    match frame.pixels() {
        Pixels::PackedRgb(rgb) => {
            s0 = wymix(s0 ^ 1, FP_P0);
            (s0, s1) = mix_u16_slice(s0, s1, rgb);
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y,
            cb,
            cr,
        } => {
            s0 = wymix(s0 ^ 2, FP_P0);
            s1 = wymix(s1 ^ subsampling_tag(*subsampling), FP_P2);
            (s0, s1) = mix_u16_slice(s0, s1, y);
            (s0, s1) = mix_u16_slice(s0, s1, cb);
            (s0, s1) = mix_u16_slice(s0, s1, cr);
        }
        Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        } => {
            s0 = wymix(s0 ^ 3, FP_P0);
            s1 = wymix(s1 ^ subsampling_tag(*subsampling), FP_P2);
            (s0, s1) = mix_u8_slice(s0, s1, y);
            (s0, s1) = mix_u8_slice(s0, s1, cb);
            (s0, s1) = mix_u8_slice(s0, s1, cr);
        }
    }
    wymix(s0 ^ FP_P0, s1 ^ FP_P1)
}

fn merge_even_odd_fingerprints(dst: &mut Vec<u64>, even: &[u64], odd: &[u64]) {
    dst.reserve(even.len() + odd.len());
    let pairs = even.len().min(odd.len());
    for i in 0..pairs {
        dst.push(even[i]);
        dst.push(odd[i]);
    }
    dst.extend_from_slice(&even[pairs..]);
    dst.extend_from_slice(&odd[pairs..]);
}

/// What part of a video a [`ParallelAnalyzer`] reports on, and how it runs. Apart from
/// `time_range`, `margins` and `flash_maps`, no option changes a result, only how fast it comes and how much
/// memory the analysis holds. The default measures the whole video on the calling thread alone and keeps no
/// frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParallelOptions {
    /// The part of the video to report on, or `None` for all of it. See
    /// [`AnalyzerOptions::time_range`].
    pub time_range: Option<TimeRange>,
    /// What the analysis reads around the time range, or `None` for the margins the rule sets need.
    /// See [`AnalyzerOptions::margins`].
    pub margins: Option<Margins>,
    /// The threads the analysis works on.
    pub threads: NonZeroUsize,
    /// Whether patterns are first held against bounds and only the frames the bounds leave open
    /// are measured in detail, from the frames [`ParallelAnalyzer::replay_stretches`] asks for.
    /// It takes at least 4 threads, progressive SDR frames and the whole video, and otherwise
    /// every frame is measured in detail at once.
    pub pattern_bounds: bool,
    /// How many bytes of source frames at possible failures are kept for
    /// [`ParallelAnalyzer::take_pictures`]. Each flash worker also keeps up to 32 recent input
    /// pictures while a failure can still be dated to them.
    pub image_bytes: u64,
    /// How many frames can wait for the analysis, from 1 to 128. A larger queue needs more
    /// memory. A number outside takes the nearest one inside.
    pub queue_capacity: usize,
    /// How many threads hold patterns against bounds at once, each with buffers of its own, or
    /// `None` for a number that follows from `threads`. It has no effect where
    /// [`Self::pattern_bounds`] has none.
    pub pattern_workers: Option<usize>,
    /// How many frames can wait for their pattern bounds, at least 1, or `None` for a default
    /// sized from the pattern workers and picture dimensions (at least two All-6 batches plus a
    /// reserve up to 1080p, scaled down by luminance bytes for larger pictures). Each holds
    /// buffers. It has no effect where [`Self::pattern_bounds`] has none.
    pub pattern_queue: Option<usize>,
    /// How many frames are analysed together at most, at least 1, or `None` for as many as go
    /// fastest. Fewer hold less memory. It has no effect where [`Self::pattern_bounds`] has none.
    pub batch_frames: Option<usize>,
    /// How many bytes of recent frames are kept, so that patterns in them can be measured in
    /// detail without decoding those frames again. It has no effect where
    /// [`Self::pattern_bounds`] has none.
    pub recent_bytes: usize,
    /// Whether the results have flash maps, see [`AnalyzerOptions::flash_maps`].
    pub flash_maps: bool,
}

impl Default for ParallelOptions {
    fn default() -> Self {
        Self {
            time_range: None,
            margins: None,
            threads: NonZeroUsize::MIN,
            pattern_bounds: false,
            image_bytes: 0,
            queue_capacity: QUEUE,
            pattern_workers: None,
            pattern_queue: None,
            batch_frames: None,
            recent_bytes: 0,
            flash_maps: false,
        }
    }
}

/// Measures whole rule sets, retaining the rule selection's order and its frame history.
pub struct ParallelAnalyzer {
    analyzers: Vec<Analyzer>,
    order: Vec<RuleSetId>,
    captures: BTreeMap<u64, Arc<Frame>>,
    captures_per_worker: usize,
    window: ReplayWindow,
    /// Only the caller supplies frames from outside the retained window.
    /// A per-analysis key lets us check every sample without storing another copy.
    replay_key: [u64; 2],
    fingerprints: Vec<u64>,
    queue_capacity: usize,
    /// When set by a single-stream caller, releases dead Pass-1 flash and batch buffers right
    /// before draining `flush_async_pattern_bounds` at the end of [`Self::feed_using`].
    release_flash_on_feed_end: bool,
}

type PictureSink<'a> = dyn FnMut(u64, Arc<Frame>) + Send + 'a;

#[derive(Default)]
struct Captures {
    recent: VecDeque<Arc<Frame>>,
    saved: BTreeMap<u64, Arc<Frame>>,
    seen_sink: HashSet<u64>,
}

fn find_in_window(
    pictures: &VecDeque<Arc<Frame>>,
    frames_seen: u64,
    frame_idx: u64,
    target: &Frame,
) -> Option<Arc<Frame>> {
    let oldest = frames_seen.saturating_sub(pictures.len() as u64);
    if let Some(offset) = frame_idx.checked_sub(oldest)
        && let Ok(idx) = usize::try_from(offset)
        && let Some(candidate) = pictures.get(idx)
        && std::ptr::eq(candidate.as_ref(), target)
    {
        return Some(Arc::clone(candidate));
    }
    pictures
        .iter()
        .rev()
        .find(|candidate| std::ptr::eq(candidate.as_ref(), target))
        .map(Arc::clone)
}

impl Captures {
    fn observe(
        &mut self,
        frame: Arc<Frame>,
        analyzer: &Analyzer,
        limit: usize,
        sink: &mut Option<&mut PictureSink<'_>>,
    ) {
        if self.saved.len() >= limit {
            return;
        }
        self.recent.push_back(frame);
        if self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        for edge in analyzer
            .flash_spans()
            .flat_map(super::spans::Spans::recent_edges)
        {
            self.keep(edge, limit, sink);
        }
    }

    /// Keeps the last frame of each failure still open when the last frame was offered.
    fn end(&mut self, analyzer: &Analyzer, limit: usize, sink: &mut Option<&mut PictureSink<'_>>) {
        for end in analyzer
            .flash_spans()
            .filter_map(super::spans::Spans::open_end)
        {
            self.keep(end, limit, sink);
        }
    }

    /// Keeps the frame `at`, the first or the last of a failure, when it is among the recent
    /// frames and was not kept before.
    fn keep(&mut self, at: FrameTime, limit: usize, sink: &mut Option<&mut PictureSink<'_>>) {
        let kept = if sink.is_some() {
            self.seen_sink.contains(&at.frame)
        } else {
            self.saved.len() >= limit || self.saved.contains_key(&at.frame)
        };
        if kept {
            return;
        }
        let picture = self
            .recent
            .iter()
            .rev()
            .find(|frame| frame.timestamp() == at.timestamp)
            .map(Arc::clone);
        if let Some(sink) = sink {
            self.seen_sink.insert(at.frame);
            if let Some(picture) = picture {
                sink(at.frame, picture);
            }
        } else if let Some(picture) = picture {
            self.saved.insert(at.frame, picture);
        }
    }
}

#[derive(Default)]
pub(super) struct ReplayWindow {
    pub(super) pictures: VecDeque<Arc<Frame>>,
    used: usize,
    pub(super) budget: usize,
}

impl ReplayWindow {
    fn size(frame: &Frame) -> usize {
        match frame.pixels() {
            Pixels::PackedRgb(rgb) => 2 * rgb.capacity() + 128,
            Pixels::PlanarYCbCr { y, cb, cr, .. } => {
                2 * (y.capacity() + cb.capacity() + cr.capacity()) + 128
            }
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                y.capacity() + cb.capacity() + cr.capacity() + 128
            }
        }
    }

    fn save(&mut self, frame: &Arc<Frame>) {
        self.used += Self::size(frame);
        self.pictures.push_back(Arc::clone(frame));
        self.trim();
    }

    pub(super) fn near_eviction(&self) -> bool {
        let frame_bytes = self.pictures.back().map_or(0, |f| Self::size(f));
        self.pictures.len() >= 224
            || self.used.saturating_add(frame_bytes.saturating_mul(32)) > self.budget
    }

    fn trim(&mut self) {
        while self.used > self.budget || self.pictures.len() > 256 {
            if let Some(old) = self.pictures.pop_front() {
                self.used -= Self::size(&old);
            }
        }
    }
}

impl ParallelAnalyzer {
    #[cfg(test)]
    pub(super) fn primary_mut(&mut self) -> &mut Analyzer {
        &mut self.analyzers[0]
    }

    /// Reuse decoded frames while they fit in the supplied byte budget. Set before the first frame.
    pub(super) fn keep_recent(&mut self, bytes: usize) {
        if self.analyzers.len() == 1 && self.analyzers[0].ledger.is_some() {
            self.window.budget = bytes;
        }
    }

    /// Marks that the first pass has ended on every analyzer so any subsequent frame offer
    /// returns [`AnalysisError::Pass1BuffersReleased`] while empty feeds, replay and finishing
    /// continue to work.
    fn mark_first_pass_ended(&mut self) {
        for analyzer in &mut self.analyzers {
            analyzer.pass1_released = true;
        }
    }

    /// Finish all pattern stretches still in memory before opening the file again.
    /// Ends the first pass: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn replay_recent(&mut self, end: Option<Timestamp>, mut picture: impl FnMut(u64, &Frame)) {
        self.mark_first_pass_ended();
        if self.window.budget > 0 {
            let analysis = &mut self.analyzers[0];
            analysis.flush_async_pattern_bounds();
            analysis.use_window(
                &self.window.pictures,
                WindowEnd::Finished(end),
                &mut picture,
            );
            analysis.release_window();
            self.window = ReplayWindow::default();
        }
    }

    /// Like [`Self::replay_recent`], passing owned [`Arc<Frame>`] handles from the retained
    /// window so the caller can thumbnail and encode off-thread without copying frame pixels.
    /// Ends the first pass: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn replay_recent_arc(
        &mut self,
        end: Option<Timestamp>,
        mut picture: impl FnMut(u64, Arc<Frame>),
    ) {
        self.mark_first_pass_ended();
        if self.window.budget > 0 {
            let analysis = &mut self.analyzers[0];
            analysis.flush_async_pattern_bounds();
            let frames_seen = analysis.frames;
            let pictures_ref = &self.window.pictures;
            let mut adapter = |frame_idx: u64, frame: &Frame| {
                let arc = find_in_window(pictures_ref, frames_seen, frame_idx, frame)
                    .unwrap_or_else(|| Arc::new(frame.clone()));
                picture(frame_idx, arc);
            };
            analysis.use_window(pictures_ref, WindowEnd::Finished(end), &mut adapter);
            analysis.release_window();
            self.window = ReplayWindow::default();
        }
    }

    /// Sets up the analysis of a video whose frames all have `format`, seen under
    /// `viewing_condition`, as `options` asks.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::with_options`].
    pub fn with_options(
        rules: &[RuleSet],
        viewing: ViewingCondition,
        format: FrameFormat,
        options: ParallelOptions,
    ) -> Result<Self, AnalysisError> {
        let ParallelOptions {
            time_range,
            margins,
            threads,
            pattern_bounds,
            image_bytes,
            queue_capacity,
            pattern_workers,
            pattern_queue,
            batch_frames,
            recent_bytes,
            flash_maps,
        } = options;
        let analyzer_options = AnalyzerOptions {
            time_range,
            margins,
            threads,
            flash_maps,
        };
        let mut groups: Vec<Vec<RuleSet>> = Vec::new();
        for &rule in rules {
            if let Some(group) = groups.iter_mut().find(|group| {
                group[0].sdr_video_display == rule.sdr_video_display
                    && group[0].pattern.is_some() == rule.pattern.is_some()
            }) {
                group.push(rule);
            } else {
                groups.push(vec![rule]);
            }
        }
        let count = threads.get();
        let unique = rules
            .iter()
            .enumerate()
            .all(|(index, rule)| !rules[..index].iter().any(|other| other.id == rule.id));
        // A range can cut the last picture short, and the bounds need how long every picture
        // is shown, so patterns in a range are measured in full detail.
        let bounds = pattern_bounds
            && time_range.is_none()
            && (groups.len() > 1 || rules.iter().any(|rule| rule.pattern.is_some()))
            && count >= 4
            && unique
            && format.field_order == crate::frame::FieldOrder::Progressive
            && matches!(
                format.colour.transfer,
                crate::colour::Transfer::SdrVideo | crate::colour::Transfer::Srgb
            );
        let mut analyzer = Analyzer::with_options(rules, viewing, format, analyzer_options)?;
        let mut captures_per_worker = 0;
        if bounds {
            // Share one photometry, detection and thread pool across all rule sets and
            // run pattern bounds asynchronously as dynamic single-threaded tasks on the
            // same pool so unused pattern capacity returns to flash bands automatically.
            // Dense frames keep the spatial scans busy long enough to stall
            // the ordered reader. Leave half the pool for flash detection and
            // cap the number of full-frame scratch buffers on larger machines.
            let default_workers = if count >= 16 {
                (count / 3).clamp(4, 8)
            } else if count >= 4 {
                2
            } else {
                1
            };
            analyzer.measure_part(MeasurementPass::FlashAndBounds);
            // At first no more than the two worker allowances reserved per rule by the CLI, which can
            // ask for more below when it has memory to spare.
            analyzer.enable_async_pattern_bounds(default_workers.min(rules.len() * 2));
            analyzer.enable_pattern_replay(rules, viewing);
            let bytes = 6u64
                .saturating_mul(u64::from(format.width))
                .saturating_mul(u64::from(format.height));
            captures_per_worker = image_bytes.checked_div(bytes).map_or(0, |captures| {
                usize::try_from(captures).unwrap_or(usize::MAX)
            });
        } else {
            analyzer.measure_part(MeasurementPass::Both);
        }
        let mut analysis = Self {
            analyzers: vec![analyzer],
            order: rules.iter().map(|rule| rule.id).collect(),
            captures: BTreeMap::new(),
            captures_per_worker,
            window: ReplayWindow::default(),
            replay_key: new_replay_key(),
            fingerprints: Vec::new(),
            queue_capacity: QUEUE,
            release_flash_on_feed_end: false,
        };
        analysis.set_queue_capacity(queue_capacity);
        if let Some(workers) = pattern_workers {
            analysis.set_pattern_workers(workers);
        }
        for analyzer in &mut analysis.analyzers {
            analyzer.most_batch_frames = batch_frames;
            if let Some(frames) = pattern_queue {
                analyzer.limit_pattern_queue(frames);
            }
        }
        if recent_bytes > 0 {
            analysis.keep_recent(recent_bytes);
        }
        Ok(analysis)
    }

    /// The analysis of a whole video with every other option at its default.
    #[cfg(test)]
    pub(super) fn new(
        rules: &[RuleSet],
        viewing: ViewingCondition,
        format: FrameFormat,
        threads: NonZeroUsize,
        pattern_bounds: bool,
        image_bytes: u64,
    ) -> Result<Self, AnalysisError> {
        let options = ParallelOptions {
            threads,
            pattern_bounds,
            image_bytes,
            ..ParallelOptions::default()
        };
        Self::with_options(rules, viewing, format, options)
    }

    /// Raises or adjusts the asynchronous pattern pre-scan concurrency limit when the
    /// caller has verified memory headroom for additional worker scratch buffers.
    pub(super) fn set_pattern_workers(&mut self, workers: usize) {
        if self.analyzers.len() == 1 && self.analyzers[0].pass.uses_bounds() {
            self.analyzers[0].enable_async_pattern_bounds(workers);
        }
    }

    /// Sets the input queue capacity (clamped to `1..=128`) when the caller has budgeted memory for
    /// larger lookahead queues.
    pub(super) fn set_queue_capacity(&mut self, capacity: usize) {
        self.queue_capacity = capacity.clamp(1, QUEUE_LARGE);
    }

    /// Sets which pattern scans the analysis sees early. The rule sets must share one analysis.
    #[cfg(test)]
    pub(super) fn see_scans(&mut self, seen: super::pattern_async::ScansSeen) {
        let [analyzer] = &mut self.analyzers[..] else {
            panic!("one analysis");
        };
        let pool = analyzer.async_pattern.as_mut();
        pool.expect("pattern scans on other threads").see(seen);
    }

    /// Lets each pattern scan of the first pass read its frame in a way drawn from `seed`. The rule
    /// sets must share one analysis.
    #[cfg(test)]
    pub(super) fn draw_pattern_readings(&mut self, seed: u32) {
        let [analyzer] = &mut self.analyzers[..] else {
            panic!("one analysis");
        };
        let pool = analyzer.async_pattern.as_ref();
        let pool = pool.expect("pattern scans on other threads");
        pool.draw_readings(seed);
    }

    /// The analysis with flash maps, for tests that set it up with [`Self::new`].
    #[cfg(test)]
    #[must_use]
    pub(super) fn map_flashes(mut self) -> Self {
        self.analyzers = self
            .analyzers
            .into_iter()
            .map(Analyzer::map_flashes)
            .collect();
        self
    }

    /// Configured input queue capacity (number of buffered decoded frames ahead of analysis).
    #[must_use]
    pub fn queue_capacity(&self) -> usize {
        self.queue_capacity
    }

    /// Configured concurrency limit for asynchronous pattern-bound pre-scans (`0` when inactive).
    #[must_use]
    pub fn pattern_workers(&self) -> usize {
        if self.analyzers.len() == 1 {
            self.analyzers[0].async_pattern_workers()
        } else {
            0
        }
    }

    /// How many frames can wait for their pattern bounds (`0` when inactive).
    #[must_use]
    pub fn pattern_queue(&self) -> usize {
        match self.analyzers.as_slice() {
            [analyzer] => analyzer.pattern_queue(),
            _ => 0,
        }
    }

    /// The most frames analysed together as [`ParallelOptions::batch_frames`] states it.
    #[must_use]
    pub fn batch_frames(&self) -> Option<usize> {
        self.analyzers.first()?.most_batch_frames
    }

    /// How far the scans that serve two rule sets at once got in reading fewer lines, after
    /// [`Self::feed`] and before a replay. All zero when no such scan ran.
    #[doc(hidden)]
    #[must_use]
    pub fn shared_pattern_scans(&self) -> SharedPatternScans {
        match self.analyzers.as_slice() {
            [analyzer] => analyzer.shared_pattern_scans(),
            _ => SharedPatternScans::default(),
        }
    }

    /// How many frames were read a second time for the detailed pattern reading from the latest
    /// frames in memory, not from the file. A frame read again with a longer history counts again.
    /// The results never depend on it. Why anyone counts:
    /// `docs/adr/0501-a-check-runs-the-command-on-more-threads-than-the-runner-has.md`.
    #[doc(hidden)]
    #[must_use]
    pub fn frames_read_from_memory(&self) -> u64 {
        self.analyzers
            .iter()
            .filter_map(|analyzer| analyzer.ledger.as_ref())
            .map(|ledger| ledger.read_from_memory())
            .sum()
    }

    /// Byte budget for keeping recent decoded frames in memory for zero-seek pattern replay.
    #[must_use]
    pub fn recent_budget(&self) -> usize {
        self.window.budget
    }

    /// Whether Pass 1 runs the bounded pattern pre-scan with deferred replay rather than full
    /// inline pattern analysis on every frame.
    #[must_use]
    pub fn uses_bounds_pass(&self) -> bool {
        self.analyzers.len() == 1 && self.analyzers[0].pass.uses_bounds()
    }

    /// How close two frames in a row have to be for a rule set to stop reading the count of another one
    /// and to keep its own, which takes more memory. `None` when no rule set reads another's count. The
    /// command asks before the first frame. Why:
    /// `docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.
    #[must_use]
    pub fn shares_a_count_until(&self) -> Option<Interval> {
        self.analyzers
            .iter()
            .filter_map(Analyzer::shares_a_count_until)
            .reduce(|one, other| {
                if other.is_longer_than(one) {
                    other
                } else {
                    one
                }
            })
    }

    /// Whether every measured pattern bound was conclusive.
    #[must_use]
    pub fn resolved(&self) -> bool {
        self.analyzers.iter().all(Analyzer::pattern_bounds_resolved)
    }

    /// Source frames at potential flash onsets, indexed by their original position.
    pub fn take_pictures(&mut self) -> BTreeMap<u64, Arc<Frame>> {
        core::mem::take(&mut self.captures)
    }

    /// Leaves the groups that only bound the patterns without a result, so that the caller analyses the
    /// video again with the detailed detector.
    fn need_the_detailed_detector(&mut self) {
        for analyzer in &mut self.analyzers {
            if analyzer.pass.uses_bounds() {
                analyzer.unresolved = true;
                analyzer.ledger = None;
                analyzer.lazy_red_share = None;
                analyzer.lazy_red_share_extra = None;
            }
        }
    }

    /// Offers each frame to every group. Once a bound needs detailed history the callback
    /// receives [`Offered::Ended`] on the next offer, and [`Self::resolved`] is false. So it does at a
    /// frame with [`Frame::stripe_lines`], which the bounds don't read.
    ///
    /// # Errors
    ///
    /// Returns [`AnalysisError::Pass1BuffersReleased`] when a frame is offered after Pass-1
    /// buffers were released, a worker failure when threads do not start, or the errors of
    /// [`Analyzer::offer`].
    ///
    /// # Panics
    ///
    /// Propagates a panic from the source or an analysis worker.
    pub fn feed<T>(
        &mut self,
        source: impl FnOnce(
            &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
        ) -> T,
    ) -> Result<T, AnalysisError> {
        self.feed_using(source, None)
    }

    /// Offers frames as in [`Self::feed`]. When the parallel bounds pass would
    /// retain a flash picture, the caller gets the source frame while it is
    /// still available. The caller manages storage and can see a position
    /// more than once.
    ///
    /// # Errors
    ///
    /// Returns the same analysis errors as [`Self::feed`].
    pub fn feed_with_pictures<T>(
        &mut self,
        source: impl FnOnce(
            &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
        ) -> T,
        mut picture: impl FnMut(u64, &Frame) + Send,
    ) -> Result<T, AnalysisError> {
        let mut adapter = |position, frame: Arc<Frame>| picture(position, &frame);
        self.feed_using(source, Some(&mut adapter))
    }

    /// Like [`Self::feed_with_pictures`], passing an [`Arc<Frame>`] so the caller can hand
    /// retained pictures to background thumbnail/encoding workers without copying frame pixels.
    ///
    /// # Errors
    ///
    /// Returns the same analysis errors as [`Self::feed`].
    pub fn feed_with_arc_pictures<T>(
        &mut self,
        source: impl FnOnce(
            &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
        ) -> T,
        mut picture: impl FnMut(u64, Arc<Frame>) + Send,
    ) -> Result<T, AnalysisError> {
        self.feed_using(source, Some(&mut picture))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the source loop and the image workers run in one thread scope and share its channels and the stop flag"
    )]
    fn feed_using<T>(
        &mut self,
        source: impl FnOnce(
            &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
        ) -> T,
        mut sink: Option<&mut PictureSink<'_>>,
    ) -> Result<T, AnalysisError> {
        let release_flash_on_feed_end = core::mem::take(&mut self.release_flash_on_feed_end);
        if self.analyzers.iter().any(|a| a.pass1_released) {
            let mut offered_after_release = false;
            let value = source(&mut |_, _| {
                offered_after_release = true;
                Err(AnalysisError::Pass1BuffersReleased)
            });
            return if offered_after_release {
                Err(AnalysisError::Pass1BuffersReleased)
            } else {
                Ok(value)
            };
        }
        let image_workers = self.analyzers.len();
        let limit = self
            .captures_per_worker
            .saturating_sub(self.captures.len().div_ceil(image_workers));
        let (first, others) = self
            .analyzers
            .split_first_mut()
            .ok_or(AnalysisError::NoFrames)?;
        let window = &mut self.window;
        if others.is_empty() && !first.pass.uses_bounds() {
            let mut offered_any = false;
            let value = source(&mut |frame, next| {
                let offered = first.offer(&frame, next)?;
                offered_any = true;
                Ok(offered)
            });
            if release_flash_on_feed_end && offered_any {
                first.pass1_released = true;
            }
            return Ok(value);
        }
        let incomplete = AtomicBool::new(false);
        let mut has_stripe_lines = false;
        let fed = thread::scope(|scope| {
            if others.is_empty() && first.pass.uses_bounds() {
                let (sender, frames) = mpsc::sync_channel::<FrameJob>(self.queue_capacity);
                let incomplete = &incomplete;
                let worker = thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let bands = Arc::clone(&first.bands);
                        bands.install(move || {
                            let mut captures = Captures::default();
                            let frames_before = first.frames;
                            let mut eof = false;
                            first.offer_stream(
                                Some(window),
                                &mut |queue, min_launch, target| {
                                    if eof {
                                        return;
                                    }
                                    let min_needed = min_launch.min(target);
                                    while queue.len() < target {
                                        match frames.try_recv() {
                                            Ok(job) => queue.push_back(job),
                                            Err(mpsc::TryRecvError::Empty) => break,
                                            Err(mpsc::TryRecvError::Disconnected) => {
                                                eof = true;
                                                break;
                                            }
                                        }
                                    }
                                    while !eof && queue.len() < min_needed {
                                        if let Ok(job) = frames.recv() {
                                            queue.push_back(job);
                                        } else {
                                            eof = true;
                                            break;
                                        }
                                    }
                                    while !eof && queue.len() < target {
                                        match frames.try_recv() {
                                            Ok(job) => queue.push_back(job),
                                            Err(mpsc::TryRecvError::Empty) => break,
                                            Err(mpsc::TryRecvError::Disconnected) => {
                                                eof = true;
                                                break;
                                            }
                                        }
                                    }
                                },
                                &mut |event, analyzer, window_opt| match event {
                                    super::batch::StreamEvent::Frame {
                                        job: (frame, _),
                                        ran_window_in_batch,
                                    } => {
                                        if !analyzer.pattern_bounds_resolved() {
                                            incomplete.store(true, Ordering::Relaxed);
                                            return;
                                        }
                                        if let Some(window) = window_opt
                                            && window.budget > 0
                                        {
                                            window.save(&frame);
                                            if analyzer.frames.is_multiple_of(16)
                                                || window.near_eviction()
                                            {
                                                analyzer
                                                    .certify_lazy_red_from_window(&window.pictures);
                                            }
                                            if !ran_window_in_batch && analyzer.frames % 32 == 0 {
                                                let frames_seen = analyzer.frames;
                                                let pictures_ref = &window.pictures;
                                                let near_eviction = window.near_eviction();
                                                let mut window_capture =
                                                    |frame_idx: u64, captured: &Frame| {
                                                        if let Some(s) = sink.as_deref_mut() {
                                                            let arc = find_in_window(
                                                                pictures_ref,
                                                                frames_seen,
                                                                frame_idx,
                                                                captured,
                                                            )
                                                            .unwrap_or_else(|| {
                                                                Arc::new(captured.clone())
                                                            });
                                                            s(frame_idx, arc);
                                                        }
                                                    };
                                                analyzer.use_window(
                                                    pictures_ref,
                                                    WindowEnd::Reading { near_eviction },
                                                    &mut window_capture,
                                                );
                                            }
                                        }
                                        captures.observe(frame, analyzer, limit, &mut sink);
                                    }
                                    super::batch::StreamEvent::ReplayCapture(frame_idx, frame) => {
                                        if let Some(s) = sink.as_deref_mut() {
                                            s(frame_idx, frame);
                                        }
                                    }
                                },
                            )?;
                            captures.end(first, limit, &mut sink);
                            if release_flash_on_feed_end && first.frames > frames_before {
                                // An empty feed offers no frames, so keep Pass-1 flash state alive
                                // if the caller feeds frames afterwards.
                                first.release_pass1_flash_only();
                            }
                            first.flush_async_pattern_bounds();
                            if !first.pattern_bounds_resolved() {
                                incomplete.store(true, Ordering::Relaxed);
                            }
                            Ok::<_, AnalysisError>(captures.saved)
                        })
                    })
                    .map_err(AnalysisError::threads_not_started)?;
                let fp_cap = (self.queue_capacity / 2).max(1);
                let (fp_even_send, fp_even_recv) = mpsc::sync_channel::<Arc<Frame>>(fp_cap);
                let (fp_odd_send, fp_odd_recv) = mpsc::sync_channel::<Arc<Frame>>(fp_cap);
                let fp_key = self.replay_key;
                let fp_even_worker = thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let mut fps = Vec::new();
                        for frame in fp_even_recv {
                            fps.push(fingerprint_frame(fp_key, &frame));
                        }
                        fps
                    })
                    .map_err(AnalysisError::threads_not_started)?;
                let fp_odd_worker = thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let mut fps = Vec::new();
                        for frame in fp_odd_recv {
                            fps.push(fingerprint_frame(fp_key, &frame));
                        }
                        fps
                    })
                    .map_err(AnalysisError::threads_not_started)?;
                let mut fp_odd = false;
                let result = source(&mut |frame, next| {
                    // The bounds read each frame as it is.
                    has_stripe_lines |= frame.stripe_lines().is_some();
                    if has_stripe_lines || incomplete.load(Ordering::Relaxed) {
                        return Ok(Offered::Ended);
                    }
                    let frame = Arc::new(frame);
                    let fp_frame = Arc::clone(&frame);
                    if sender.send((frame, next)).is_err() {
                        return Ok(Offered::Ended);
                    }
                    let send_res = if fp_odd {
                        fp_odd_send.send(fp_frame)
                    } else {
                        fp_even_send.send(fp_frame)
                    };
                    fp_odd = !fp_odd;
                    if send_res.is_err() {
                        return Ok(Offered::Ended);
                    }
                    Ok(Offered::Analysed)
                });
                drop(sender);
                drop(fp_even_send);
                drop(fp_odd_send);
                let saved = worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
                self.captures.extend(saved);
                let even_fps = fp_even_worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                let odd_fps = fp_odd_worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                merge_even_odd_fingerprints(&mut self.fingerprints, &even_fps, &odd_fps);
                // The bounds worker sets `first.pass1_released` directly inside
                // `release_pass1_flash_only` when an armed feed offers frames.
                return Ok((result, false));
            }
            let mut senders = Vec::new();
            let mut workers = Vec::new();
            for analyzer in others {
                let (sender, frames) = mpsc::sync_channel::<FrameJob>(self.queue_capacity);
                senders.push(sender);
                let incomplete = &incomplete;
                workers.push(
                    thread::Builder::new()
                        .spawn_scoped(scope, move || {
                            let mut captures = Captures::default();
                            for (frame, next) in frames {
                                analyzer.offer(&frame, next)?;
                                if !analyzer.pattern_bounds_resolved() {
                                    incomplete.store(true, Ordering::Relaxed);
                                    break;
                                }
                                captures.observe(frame, analyzer, limit, &mut None);
                            }
                            captures.end(analyzer, limit, &mut None);
                            Ok::<_, AnalysisError>(captures.saved)
                        })
                        .map_err(AnalysisError::threads_not_started)?,
                );
            }
            let mut captures = Captures::default();
            let mut offered_any = false;
            let result = source(&mut |frame, next| {
                if incomplete.load(Ordering::Relaxed) {
                    return Ok(Offered::Ended);
                }
                let frame = Arc::new(frame);
                for sender in &senders {
                    if sender.send((Arc::clone(&frame), next)).is_err() {
                        return Ok(Offered::Ended);
                    }
                }
                let offered = first.offer(&frame, next)?;
                offered_any = true;
                if first.pattern_bounds_resolved() {
                    captures.observe(frame, first, limit, &mut None);
                } else {
                    // This frame was analysed. Stop the next offer so a first-frame
                    // replay still tells the decoder it read a picture.
                    incomplete.store(true, Ordering::Relaxed);
                }
                Ok(offered)
            });
            drop(senders);
            captures.end(first, limit, &mut None);
            self.captures.extend(captures.saved);
            for worker in workers {
                self.captures.extend(
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?,
                );
            }
            Ok((result, offered_any))
        });
        if has_stripe_lines {
            self.need_the_detailed_detector();
        }
        fed.map(|(result, offered_any)| {
            if release_flash_on_feed_end && offered_any {
                self.mark_first_pass_ended();
            }
            result
        })
    }

    /// The stretches of frames, by position from 0 and inclusive, in order, whose patterns
    /// the analysis measures again in detail through [`Self::replay`] once every frame was
    /// offered. `end` is the end of the last frame, as for [`Self::finish`].
    /// Ends the first pass: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn replay_stretches(&mut self, end: Option<Timestamp>) -> Vec<(u64, u64)> {
        self.mark_first_pass_ended();
        self.window = ReplayWindow::default();
        self.analyzers
            .iter_mut()
            .flat_map(|analyzer| analyzer.replay_stretches(end))
            .map(|(first, last)| (u64::from(first - 1), u64::from(last - 1)))
            .collect()
    }

    /// Signals that the next `feed*` call supplies the complete input stream so dead Pass-1
    /// flash and batch buffers can be freed before draining in-flight pattern bounds at EOF.
    /// Offering any frame after that non-empty feed returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn release_flash_on_feed_end(&mut self) {
        self.release_flash_on_feed_end = true;
    }

    /// Releases dead Pass-1 flash and batch buffers once all frames have been offered, before
    /// [`Self::replay_recent`] / [`Self::replay_recent_arc`] allocates a detailed replay analyzer
    /// for frames still in the retained window. Returns `true` when buffers were released.
    /// Ends the first pass: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn release_pass1_flash_buffers(&mut self) -> bool {
        self.mark_first_pass_ended();
        if self.analyzers.len() != 1 || self.window.budget == 0 {
            return false;
        }
        self.analyzers[0].release_pass1_flash_buffers();
        true
    }

    /// Releases dead Pass-1 buffers early before parallel replay when at least one pattern
    /// replay stretch or deferred red-share stretch is pending.
    ///
    /// Returns `true` when Pass-1 buffers were released (signaling callers that an OS heap
    /// trim can reclaim arenas before parallel replay or lazy Level-2 allocates worker buffers).
    /// Idempotent with the release performed inside [`Self::replay_parallel`]. Ends the first
    /// pass even when returning `false`: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn release_pass1_buffers_if_ready(&mut self) -> bool {
        self.mark_first_pass_ended();
        if self.analyzers.len() != 1 {
            return false;
        }
        let analyzer = &mut self.analyzers[0];
        let total_pending = analyzer.pending_replay_stretch_count();
        let lazy_pending = analyzer.lazy_red_pending_stretch_count();
        if analyzer.ledger.is_none()
            || ((total_pending == 0 || analyzer.timeline.is_none()) && lazy_pending == 0)
        {
            return false;
        }
        if let Some(ledger) = analyzer.ledger.as_deref_mut() {
            ledger.bound_scratches = Vec::new();
        }
        analyzer.release_pass1_buffers();
        true
    }

    /// Replays all independent pattern stretches concurrently across `workers` threads when
    /// multiple stretches remain after Pass 1. Returns `true` if parallel replay handled all
    /// stretches (including per-stretch trial retries), or `false` if the caller should run
    /// the sequential [`Self::replay_stretches`] / [`Self::replay`] path instead. Ends the first
    /// pass even when returning `false`: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn replay_parallel<R, MakeReader, ReadStretch>(
        &mut self,
        end: Option<Timestamp>,
        workers: usize,
        make_reader: MakeReader,
        read_stretch: ReadStretch,
    ) -> bool
    where
        MakeReader: Fn() -> R + Sync,
        ReadStretch: Fn(
                &mut R,
                u64,
                u64,
                Option<Timestamp>,
                &dyn Fn(u64) -> bool,
                &mut dyn FnMut(u64, Option<Frame>) -> bool,
            ) + Sync,
    {
        self.replay_parallel_inner(end, workers, make_reader, read_stretch, None)
    }

    /// Like [`Self::replay_parallel`], also invoking `capture(position, frame)` for the first and
    /// the last frame of each pattern failure in a replayed stretch, at zero-based `position`. A
    /// failure that spans two stretches gives a frame more. Ends the first pass even when
    /// returning `false`: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn replay_parallel_with_pictures<R, MakeReader, ReadStretch, Capture>(
        &mut self,
        end: Option<Timestamp>,
        workers: usize,
        make_reader: MakeReader,
        read_stretch: ReadStretch,
        capture: Capture,
    ) -> bool
    where
        MakeReader: Fn() -> R + Sync,
        ReadStretch: Fn(
                &mut R,
                u64,
                u64,
                Option<Timestamp>,
                &dyn Fn(u64) -> bool,
                &mut dyn FnMut(u64, Option<Frame>) -> bool,
            ) + Sync,
        Capture: Fn(u64, Arc<Frame>) + Sync,
    {
        self.replay_parallel_inner(end, workers, make_reader, read_stretch, Some(&capture))
    }

    fn replay_parallel_inner<R, MakeReader, ReadStretch>(
        &mut self,
        end: Option<Timestamp>,
        workers: usize,
        make_reader: MakeReader,
        read_stretch: ReadStretch,
        capture: Option<&(dyn Fn(u64, Arc<Frame>) + Sync)>,
    ) -> bool
    where
        MakeReader: Fn() -> R + Sync,
        ReadStretch: Fn(
                &mut R,
                u64,
                u64,
                Option<Timestamp>,
                &dyn Fn(u64) -> bool,
                &mut dyn FnMut(u64, Option<Frame>) -> bool,
            ) + Sync,
    {
        self.mark_first_pass_ended();
        if self.analyzers.len() != 1 || workers <= 1 {
            return false;
        }
        if self.analyzers[0].pending_replay_stretch_count() == 0 {
            return false;
        }
        self.window = ReplayWindow::default();
        let fingerprints = &self.fingerprints;
        let replay_key = self.replay_key;
        let verify = |position: u64, frame: &Frame| {
            let expected = usize::try_from(position)
                .ok()
                .and_then(|i| fingerprints.get(i));
            expected == Some(&fingerprint_frame(replay_key, frame))
        };
        self.analyzers[0].replay_stretches_parallel(
            end,
            workers,
            &make_reader,
            &read_stretch,
            &verify,
            capture,
        )
    }

    /// Timestamps recorded during Pass 1 for the first frame of each replay stretch.
    #[must_use]
    pub fn replay_stretch_timestamps(&self, stretches: &[(u64, u64)]) -> Vec<Option<Timestamp>> {
        let timeline = self.analyzers.first().and_then(|a| a.timeline.as_ref());
        stretches
            .iter()
            .map(|&(first, _)| {
                let timeline = timeline?;
                let number = u32::try_from(first.checked_add(1)?).ok()?;
                (number >= 1 && number <= timeline.frames()).then(|| timeline.timestamp(number))
            })
            .collect()
    }

    /// The failures of the limits on flashes that the first pass has shown, for each rule set in the
    /// requested order, once that pass is over. After [`Self::release_pass1_buffers_if_ready`] gave
    /// `true` they are the failures of the result, in all that
    /// [`ToMark::counts_as`](super::ToMark::counts_as) reads, because that counts the last frames too.
    /// Without it the frames that wait for later ones can still change them. A pattern can't.
    ///
    /// `None` when the replay reads frames for the exact areas of saturated red. These can change the
    /// failures too, and the replay makes a reader for them that it drops before any worker starts.
    /// Ends the first pass: offering frames afterwards returns
    /// [`AnalysisError::Pass1BuffersReleased`].
    pub fn flash_failures_before_the_replay(&mut self) -> Option<Vec<FlashFailures>> {
        self.mark_first_pass_ended();
        let waits_for_red = self.analyzers.iter_mut().any(|analyzer| {
            // This also works out what is left to read.
            analyzer.pending_replay_stretch_count() > 0
                && analyzer.lazy_red_pending_stretch_count() > 0
        });
        if waits_for_red {
            return None;
        }
        let mut found: Vec<FlashFailures> = self
            .analyzers
            .iter()
            .flat_map(Analyzer::flash_failures_so_far)
            .collect();
        found.sort_by_key(|found| self.order.iter().position(|&id| id == found.rule_set.id));
        Some(found)
    }

    /// Allows a shortened pass when the caller can replay any remaining stretches.
    pub fn allow_retry(&mut self) {
        self.analyzers.iter_mut().for_each(Analyzer::allow_retry);
    }

    /// Whether the shortened pass has failed its history check.
    /// The caller can stop reading and request [`Self::retry_stretches`] now.
    #[must_use]
    pub fn replay_needs_retry(&self) -> bool {
        self.analyzers.iter().any(Analyzer::replay_needs_retry)
    }

    /// Stretches that need a complete history after a shorter replay.
    pub fn retry_stretches(&mut self) -> Vec<(u64, u64)> {
        self.analyzers
            .iter_mut()
            .flat_map(Analyzer::retry_stretches)
            .map(|(first, last)| (u64::from(first - 1), u64::from(last - 1)))
            .collect()
    }

    /// How many frames the bounds left for the detailed pass, over every analyzer.
    #[cfg(test)]
    fn inconclusive_frames(&self) -> u64 {
        self.analyzers
            .iter()
            .map(Analyzer::inconclusive_frames)
            .sum()
    }

    /// Takes the frame at `position` again. Every frame of [`Self::replay_stretches`] comes
    /// once, in order. A missing frame or a mismatch in position, timestamp,
    /// format or the 64-bit fingerprint of the samples leaves the bounds inconclusive.
    pub fn replay(&mut self, position: u64, frame: &Frame) {
        let number = position.checked_add(1).and_then(|n| u32::try_from(n).ok());
        let expected = usize::try_from(position)
            .ok()
            .and_then(|i| self.fingerprints.get(i));
        let Some(number) =
            number.filter(|_| expected == Some(&fingerprint_frame(self.replay_key, frame)))
        else {
            for analyzer in &mut self.analyzers {
                analyzer.unresolved = true;
                if let Some(lazy) = analyzer.lazy_red_share.as_deref_mut() {
                    lazy.mark_failed();
                }
                if let Some(extra) = analyzer.lazy_red_share_extra.as_deref_mut() {
                    extra.mark_failed();
                }
            }
            return;
        };
        for analyzer in &mut self.analyzers {
            analyzer.replay(number, frame);
        }
    }

    /// Whether the most recent replay measurements opened a pattern failure
    /// at this zero-based position. The last frame can settle two pictures.
    #[must_use]
    pub fn pattern_started_at(&self, position: u64) -> bool {
        self.analyzers.iter().any(|a| {
            a.rules
                .iter()
                .filter_map(|r| r.pattern.as_ref())
                .any(|p| p.recent_starts().any(|n| a.gate.position(n) == position))
        })
    }

    /// Returns all results in the requested order. An inconclusive bound that no replay
    /// settled returns `None` and the source must be read again with the detailed detector.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::finish`] and [`Analyzer::finish_at`].
    pub fn finish(mut self, end: Option<Timestamp>) -> Result<Option<Analysis>, AnalysisError> {
        for analyzer in &mut self.analyzers {
            if !analyzer.settle_replay(end)? {
                return Ok(None);
            }
        }
        if !self.resolved()
            || self
                .analyzers
                .iter()
                .any(|analyzer| analyzer.pass.uses_bounds() && analyzer.offered_end.is_some())
        {
            return Ok(None);
        }
        let mut finished = self.analyzers.into_iter().map(|a| match end {
            Some(end) => a.finish_at(end),
            None => a.finish(),
        });
        let mut result = finished.next().ok_or(AnalysisError::NoFrames)??;
        for other in finished {
            result.results.extend(other?.results);
        }
        result
            .results
            .sort_by_key(|r| self.order.iter().position(|id| *id == r.rule_set.id));
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::analysis::Verdict;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{BitDepth, FieldOrder, Pixels, StripeLines, TimeBase};
    use crate::rule_set::{ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, WCAG_2_3_1};

    const RULES: [RuleSet; 3] = [OFCOM_ANNEX_1, WCAG_2_3_1, ITU_R_BT1702_3];

    fn pictures(stripes: bool) -> Vec<Frame> {
        let format = FrameFormat {
            width: 128,
            height: 64,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).unwrap();
        (0..30)
            .map(|n| {
                let rgb = (0..128 * 64)
                    .flat_map(|i| {
                        let bright = if stripes {
                            (i % 128 / 4) % 2 == 0
                        } else {
                            n % 2 == 0
                        };
                        [if bright { 255 } else { 0 }; 3]
                    })
                    .collect();
                Frame::new(
                    format,
                    Timestamp { pts: n, time_base },
                    Pixels::PackedRgb(rgb),
                )
                .unwrap()
            })
            .collect()
    }

    /// Footage whose stripes persist, hold in two positions, leave gaps or reverse.
    #[derive(Clone, Copy, Debug)]
    enum Footage {
        Persistent,
        Plateau,
        Gaps,
        Reversal,
    }

    fn sequence(footage: Footage) -> Vec<Frame> {
        let sample = pictures(true);
        let format = *sample[0].format();
        let time_base = sample[0].timestamp().time_base;
        (0..48)
            .map(|n| {
                let shift = match footage {
                    Footage::Persistent | Footage::Gaps => 0,
                    Footage::Plateau => {
                        if n < 24 {
                            0
                        } else {
                            2
                        }
                    }
                    Footage::Reversal => {
                        if n < 24 {
                            n
                        } else {
                            48 - n
                        }
                    }
                };
                let blank = matches!(footage, Footage::Gaps) && n % 6 == 5;
                let rgb = (0..128 * 64)
                    .flat_map(|i| {
                        let bright = !blank && ((i % 128 + shift) / 4) % 2 == 0;
                        [if bright { 255 } else { 0 }; 3]
                    })
                    .collect();
                Frame::new(
                    format,
                    Timestamp { pts: n, time_base },
                    Pixels::PackedRgb(rgb),
                )
                .unwrap()
            })
            .collect()
    }

    fn grouped(frames: &[Frame], threads: usize) -> ParallelAnalyzer {
        let mut analysis = ParallelAnalyzer::new(
            &RULES,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(threads).unwrap(),
            true,
            1 << 24,
        )
        .unwrap();
        analysis
            .feed(|offer| {
                for (index, frame) in frames.iter().enumerate() {
                    let next = frames.get(index + 1).map(Frame::timestamp);
                    if offer(frame.clone(), next).unwrap() == Offered::Ended {
                        break;
                    }
                }
            })
            .unwrap();
        analysis
    }

    #[test]
    fn uniform_flashes_keep_the_complete_results_and_their_pictures() {
        let frames = pictures(false);
        let mut direct =
            Analyzer::new(&RULES, ViewingCondition::Default, *frames[0].format()).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        let expected = direct.finish().unwrap();
        for threads in [4, 12, 24] {
            let mut grouped = grouped(&frames, threads);
            let captured = grouped.take_pictures();
            assert!(!captured.is_empty());
            for (position, picture) in captured {
                assert_eq!(*picture, frames[usize::try_from(position).unwrap()]);
            }
            assert_eq!(grouped.finish(None).unwrap().unwrap(), expected);
        }
    }

    /// `frames` with their columns in the order 0 64 1 65 and so on, and the columns in which the pattern check
    /// finds the picture of before. In the frames as they are the stripes of [`pictures`] are twice as wide.
    fn with_columns_apart(frames: &[Frame]) -> Vec<Frame> {
        let apart = |column: usize| column / 2 + column % 2 * 64;
        let lines = Arc::new(StripeLines::new(
            (0..128)
                .map(|column| column % 64 * 2 + column / 64)
                .collect(),
            (0..64).collect(),
        ));
        frames
            .iter()
            .map(|frame| {
                let Pixels::PackedRgb(rgb) = frame.pixels() else {
                    panic!("the pictures are R'G'B'");
                };
                let moved = (0..128 * 64)
                    .flat_map(|at| {
                        let from = 3 * (at / 128 * 128 + apart(at % 128));
                        rgb[from..from + 3].to_vec()
                    })
                    .collect();
                Frame::new(*frame.format(), frame.timestamp(), Pixels::PackedRgb(moved))
                    .and_then(|frame| frame.with_stripe_lines(Arc::clone(&lines)))
                    .expect("a valid frame")
            })
            .collect()
    }

    #[test]
    fn patterns_are_measured_in_the_stripe_lines_of_the_frames() {
        let frames = pictures(true);
        let apart = with_columns_apart(&frames);
        let patterns = |frames: &[Frame]| -> Vec<_> {
            let format = *frames[0].format();
            let mut direct = Analyzer::new(&RULES, ViewingCondition::Default, format).unwrap();
            for frame in frames {
                direct.push(frame).unwrap();
            }
            let results = direct.finish().unwrap().results;
            results.into_iter().map(|result| result.pattern).collect()
        };
        let expected = patterns(&frames);
        assert!(
            expected
                .iter()
                .flatten()
                .any(|pattern| !pattern.failures.is_empty())
        );
        assert_eq!(patterns(&apart), expected);
        let without_lines: Vec<Frame> = apart
            .iter()
            .map(|frame| {
                Frame::new(*frame.format(), frame.timestamp(), frame.pixels().clone()).unwrap()
            })
            .collect();
        assert_ne!(patterns(&without_lines), expected);

        // The lines can change while the frames stay the same.
        let half = |frames: &[Frame], others: &[Frame]| [&frames[..15], &others[15..]].concat();
        assert_eq!(
            patterns(&half(&without_lines, &apart)),
            patterns(&half(&without_lines, &frames))
        );

        // The bounded pass hands such frames to the detailed detector.
        assert!(!grouped(&apart, 8).resolved());
        assert!(!grouped(&half(&pictures(false), &apart), 8).resolved());
    }

    #[test]
    fn ofcom_alone_replays_stripes_and_matches_the_direct_pass() {
        let frames = pictures(true);
        let format = *frames[0].format();
        let rules = [OFCOM_ANNEX_1];
        let mut direct = Analyzer::new(&rules, ViewingCondition::Default, format).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        let expected = direct.finish().unwrap();
        for threads in [1, 4, 8, 24] {
            let mut analysis = ParallelAnalyzer::new(
                &rules,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(threads).unwrap(),
                true,
                1 << 24,
            )
            .unwrap();
            analysis
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .unwrap();
            let stretches = analysis.replay_stretches(None);
            assert_eq!(!stretches.is_empty(), threads >= 4);
            for (first, last) in stretches {
                for position in first..=last {
                    analysis.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            assert_eq!(analysis.finish(None).unwrap().unwrap(), expected);
        }
    }

    #[test]
    fn a_replay_of_stripes_plateaus_gaps_and_reversals_matches_a_direct_pass() {
        let rules = [OFCOM_ANNEX_1];
        for footage in [
            Footage::Persistent,
            Footage::Plateau,
            Footage::Gaps,
            Footage::Reversal,
        ] {
            let frames = sequence(footage);
            let format = *frames[0].format();
            let mut direct = Analyzer::new(&rules, ViewingCondition::Default, format).unwrap();
            for frame in &frames {
                direct.push(frame).unwrap();
            }
            let expected = direct.finish().unwrap();
            let mut parallel = ParallelAnalyzer::new(
                &rules,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).unwrap(),
                true,
                1 << 24,
            )
            .unwrap();
            source(&mut parallel, &frames);
            for (first, last) in parallel.replay_stretches(None) {
                for position in first..=last {
                    parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            if matches!(footage, Footage::Persistent) {
                assert!(parallel.inconclusive_frames() > 0, "{footage:?}");
            }
            assert_eq!(
                parallel.finish(None).unwrap().unwrap(),
                expected,
                "{footage:?}"
            );
        }
    }

    #[test]
    fn replay_rejects_replaced_pixels_even_with_matching_times() {
        let stripes = pictures(true);
        let plain = pictures(false);
        let mut parallel = grouped(&stripes, 4);
        let ranges = parallel.replay_stretches(None);
        assert_ne!(ranges, Vec::new());
        for (first, last) in ranges {
            for position in first..=last {
                parallel.replay(position, &plain[usize::try_from(position).unwrap()]);
            }
        }
        assert!(parallel.finish(None).unwrap().is_none());

        // Also reject two-byte MSB flips at offsets 7 and 39 of an 8-bit planar luma plane
        // (accumulator bit 63, which collided under linear multiply-XOR).
        let format_yuv = FrameFormat {
            width: 64,
            height: 2,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let ts_yuv = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        };
        let y_base = vec![16_u8; 64 * 2];
        let mut y_flipped = y_base.clone();
        y_flipped[7] ^= 0x80;
        y_flipped[39] ^= 0x80;
        let f_base = Frame::new(
            format_yuv,
            ts_yuv,
            Pixels::PlanarYCbCr8 {
                y: y_base,
                cb: vec![128_u8; 32],
                cr: vec![128_u8; 32],
                subsampling: crate::frame::ChromaSubsampling::Cs420,
            },
        )
        .unwrap();
        let f_flipped = Frame::new(
            format_yuv,
            ts_yuv,
            Pixels::PlanarYCbCr8 {
                y: y_flipped,
                cb: vec![128_u8; 32],
                cr: vec![128_u8; 32],
                subsampling: crate::frame::ChromaSubsampling::Cs420,
            },
        )
        .unwrap();
        let mut pa = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            format_yuv,
            NonZeroUsize::new(4).unwrap(),
            true,
            1 << 20,
        )
        .unwrap();
        pa.feed(|offer| {
            assert_eq!(offer(f_base.clone(), None).unwrap(), Offered::Analysed);
        })
        .unwrap();
        pa.replay(0, &f_flipped);
        assert!(!pa.resolved());
    }

    #[test]
    fn finishing_checks_the_effective_end_used_by_a_replay() {
        let frames = pictures(true);
        let mut end = frames.last().unwrap().timestamp();
        for (extra, matches) in [(1, true), (12, false)] {
            end.pts = frames.last().unwrap().timestamp().pts + extra;
            let mut analysis = grouped(&frames, 4);
            let stretches = analysis.replay_stretches(None);
            assert_ne!(stretches, Vec::new());
            for (first, last) in stretches {
                for position in first..=last {
                    analysis.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            assert_eq!(analysis.finish(Some(end)).unwrap().is_some(), matches);
        }
    }

    #[test]
    fn an_invalid_end_time_base_is_an_error_after_replay() {
        let frames = pictures(true);
        let mut analysis = grouped(&frames, 4);
        let mut end = frames.last().unwrap().timestamp();
        end.pts += 12;
        let stretches = analysis.replay_stretches(Some(end));
        assert_ne!(stretches, Vec::new());
        for (first, last) in stretches {
            for position in first..=last {
                analysis.replay(position, &frames[usize::try_from(position).unwrap()]);
            }
        }
        end.time_base = TimeBase::new(1, 60).unwrap();
        assert!(matches!(
            analysis.finish(Some(end)),
            Err(AnalysisError::TimeBaseChanged { .. })
        ));
    }

    #[test]
    fn ordinary_feed_honours_the_replay_budget() {
        let frames = pictures(true);
        let mut parallel = with_window(&frames);
        source(&mut parallel, &frames);
        assert_eq!(parallel.window.pictures.len(), frames.len());
        parallel.replay_recent(None, |_, _| {});
        assert_eq!(parallel.replay_stretches(None), Vec::new());
        assert!(parallel.finish(None).unwrap().is_some());
    }

    fn with_window(frames: &[Frame]) -> ParallelAnalyzer {
        let mut parallel = ParallelAnalyzer::new(
            &RULES,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).unwrap(),
            true,
            1 << 24,
        )
        .unwrap();
        parallel.keep_recent(1 << 24);
        parallel
    }

    #[test]
    fn replay_stretches_work_after_a_partial_window_pass() {
        let mut frames = pictures(true);
        for pts in 30..96 {
            let first = &frames[0];
            let mut at = first.timestamp();
            at.pts = pts;
            frames.push(Frame::new(*first.format(), at, first.pixels().clone()).unwrap());
        }
        let mut parallel = with_window(&frames);
        parallel
            .feed_with_pictures(
                |offer| {
                    for (i, frame) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                },
                |_, _| {},
            )
            .unwrap();
        let ranges = parallel.replay_stretches(None);
        assert_ne!(ranges, Vec::new());
        assert_eq!(parallel.window.used, 0);
        for (first, last) in ranges {
            for position in first..=last {
                parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
            }
        }
        let mut direct =
            Analyzer::new(&RULES, ViewingCondition::Default, *frames[0].format()).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        assert_eq!(
            parallel.finish(None).unwrap().unwrap(),
            direct.finish().unwrap()
        );
    }

    #[test]
    fn a_held_stripe_panel_requires_the_detailed_history() {
        let frames = pictures(true);
        let mut direct =
            Analyzer::new(&RULES, ViewingCondition::Default, *frames[0].format()).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        let expected = direct.finish().unwrap();
        for threads in [4, 12, 24] {
            let unread = grouped(&frames, threads);
            assert_eq!(unread.finish(None).unwrap(), None);
            let mut grouped = grouped(&frames, threads);
            let stretches = grouped.replay_stretches(None);
            assert_ne!(stretches, Vec::new());
            for (first, last) in stretches {
                for position in first..=last {
                    grouped.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            assert_eq!(grouped.finish(None).unwrap().unwrap(), expected);
        }
    }

    #[test]
    fn a_moving_single_edge_allows_a_late_restart_before_a_held_panel() {
        let mut frames = pictures(true);
        let format = *frames[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        let mut lead: Vec<_> = (-30..15)
            .map(|n| {
                let rgb = (0..128 * 64)
                    .flat_map(|i| {
                        let white = if n < 0 {
                            (i % 128 + n + 30) / 4 % 2 == 0
                        } else {
                            i % 128 < n + 20
                        };
                        [if white { 255 } else { 0 }; 3]
                    })
                    .collect();
                Frame::new(
                    format,
                    Timestamp {
                        pts: n - 15,
                        time_base,
                    },
                    Pixels::PackedRgb(rgb),
                )
                .unwrap()
            })
            .collect();
        lead.append(&mut frames);
        let mut direct = Analyzer::new(&RULES, ViewingCondition::Default, format).unwrap();
        for frame in &lead {
            direct.push(frame).unwrap();
        }
        let mut analysis = grouped(&lead, 4);
        let stretches = analysis.replay_stretches(None);
        assert!(stretches.last().unwrap().0 >= 42, "{stretches:?}");
        for (first, last) in stretches {
            for position in first..=last {
                analysis.replay(position, &lead[usize::try_from(position).unwrap()]);
            }
        }
        assert_eq!(
            analysis.finish(None).unwrap().unwrap(),
            direct.finish().unwrap()
        );
    }

    #[test]
    fn shorter_replay_retries_if_a_panel_survives_the_cut() {
        let mut format = *pictures(true)[0].format();
        format.width = 64;
        format.height = 32;
        let time_base = TimeBase::new(1, 24).unwrap();
        for surviving in [false, true] {
            let frames: Vec<_> = (0..=486)
                .map(|number| {
                    let reverse = number >= 446 && number % 2 == 1;
                    let rgb = (0..64 * 32)
                        .flat_map(|i| {
                            let y = i / 64;
                            let row = if number >= 446 {
                                y < 11
                            } else if !surviving && number % 31 == 0 {
                                false
                            } else if surviving || number / 24 % 2 == 0 {
                                y < 6
                            } else {
                                y >= 26
                            };
                            let white = row && ((i % 64) / 2 % 2 == 0) != reverse;
                            let code = if i == 64 * 32 - 1 {
                                u16::try_from(number % 3 * 30).unwrap()
                            } else {
                                u16::from(white) * 255
                            };
                            [code; 3]
                        })
                        .collect();
                    Frame::new(
                        format,
                        Timestamp {
                            pts: number,
                            time_base,
                        },
                        Pixels::PackedRgb(rgb),
                    )
                    .unwrap()
                })
                .collect();
            if surviving {
                let mut exact = with_window(&frames);
                exact.keep_recent(4 * ReplayWindow::size(&frames[0].clone()));
                source(&mut exact, &frames);
                exact.replay_recent(None, |_, _| {});
                let stretches = exact.replay_stretches(None);
                assert_ne!(stretches, Vec::new());
                for (first, last) in stretches {
                    for position in first..=last {
                        exact.replay(position, &frames[usize::try_from(position).unwrap()]);
                    }
                }
                assert!(!exact.replay_needs_retry());
                assert!(exact.finish(None).unwrap().is_some());
            }
            let mut parallel = grouped(&frames, 4);
            parallel.allow_retry();
            let stretches = parallel.replay_stretches(None);
            assert!(!stretches.is_empty(), "{stretches:?}");
            'pass: for (first, last) in stretches {
                for position in first..=last {
                    parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                    if parallel.replay_needs_retry() {
                        assert!(position < 446);
                        break 'pass;
                    }
                }
            }
            assert_eq!(parallel.replay_needs_retry(), surviving);
            let retry = parallel.retry_stretches();
            assert!(!parallel.replay_needs_retry());
            assert_eq!(!retry.is_empty(), surviving);
            for (first, last) in retry {
                for position in first..=last {
                    parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            let mut direct = Analyzer::new(&RULES, ViewingCondition::Default, format).unwrap();
            for frame in &frames {
                direct.push(frame).unwrap();
            }
            assert_eq!(
                parallel.finish(None).unwrap().unwrap(),
                direct.finish().unwrap()
            );
        }
    }
    #[test]
    fn phase_checkpoint_outlives_the_256_picture_window() {
        let mut format = *pictures(true)[0].format();
        format.width = 64;
        format.height = 32;
        let time_base = TimeBase::new(1, 24).unwrap();
        for surviving in [false, true] {
            let frames: Vec<_> = (0..=486)
                .map(|number| {
                    let reverse = number >= 446 && number % 2 == 1;
                    let rgb = (0..64 * 32)
                        .flat_map(|i| {
                            let y = i / 64;
                            let row = if number >= 446 {
                                y < 11
                            } else if !surviving && number % 31 == 0 {
                                false
                            } else if surviving || number / 24 % 2 == 0 {
                                y < 6
                            } else {
                                y >= 26
                            };
                            let white = row && ((i % 64) / 2 % 2 == 0) != reverse;
                            let code = if i == 64 * 32 - 1 {
                                u16::try_from(number % 3 * 30).unwrap()
                            } else {
                                u16::from(white) * 255
                            };
                            [code; 3]
                        })
                        .collect();
                    Frame::new(
                        format,
                        Timestamp {
                            pts: number,
                            time_base,
                        },
                        Pixels::PackedRgb(rgb),
                    )
                    .unwrap()
                })
                .collect();
            let mut parallel = ParallelAnalyzer::new(
                &RULES,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).unwrap(),
                true,
                1 << 24,
            )
            .unwrap();
            parallel.keep_recent(256 * ReplayWindow::size(&frames[0].clone()));
            parallel
                .feed_with_pictures(
                    |offer| {
                        for (index, frame) in frames.iter().enumerate() {
                            let next = frames.get(index + 1).map(Frame::timestamp);
                            assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                        }
                    },
                    |_, _| {},
                )
                .unwrap();
            assert_eq!(parallel.window.pictures.len(), 256);
            parallel.replay_recent(None, |_, _| {});
            let remaining = parallel.replay_stretches(None);
            assert_eq!(!remaining.is_empty(), surviving);
            for (first, last) in remaining {
                for position in first..=last {
                    parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            let mut direct = Analyzer::new(&RULES, ViewingCondition::Default, format).unwrap();
            for frame in &frames {
                direct.push(frame).unwrap();
            }
            assert_eq!(
                parallel.finish(None).unwrap().unwrap(),
                direct.finish().unwrap()
            );
        }
    }
    fn source(analysis: &mut ParallelAnalyzer, frames: &[Frame]) {
        analysis
            .feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    if offer(frame.clone(), frames.get(i + 1).map(Frame::timestamp)).unwrap()
                        == Offered::Ended
                    {
                        break;
                    }
                }
            })
            .unwrap();
    }

    /// What the analysis with frames in memory gives when the pattern bounds stay `behind` frames
    /// behind the frames taken in.
    fn with_late_bounds(rules: &[RuleSet], frames: &[Frame], behind: usize) -> Analysis {
        let options = ParallelOptions {
            threads: NonZeroUsize::new(4).unwrap(),
            pattern_bounds: true,
            pattern_queue: Some(1_000),
            recent_bytes: 1 << 30,
            ..ParallelOptions::default()
        };
        let format = *frames[0].format();
        let mut analysis =
            ParallelAnalyzer::with_options(rules, ViewingCondition::Default, format, options)
                .unwrap();
        analysis.see_scans(crate::analysis::pattern_async::ScansSeen::Behind(behind));
        source(&mut analysis, frames);
        analysis.replay_recent(None, |_, _| {});
        for (first, last) in analysis.replay_stretches(None) {
            for position in first..=last {
                analysis.replay(position, &frames[usize::try_from(position).unwrap()]);
            }
        }
        analysis.finish(None).unwrap().expect("a result")
    }

    /// Stripes on the left `width` of 128 columns that stand still, swap light and dark once in
    /// frame number `swap`, and are gone in the frame after it. 25 frames a second.
    fn stripes_that_swap_once(width: usize, from: i64, swap: i64) -> Vec<Frame> {
        let format = *pictures(false)[0].format();
        let time_base = TimeBase::new(1, 25).unwrap();
        (1..=150_i64)
            .map(|number| {
                let light = usize::from(number == swap);
                let shown = (from..=swap).contains(&number);
                let rgb: Vec<u16> = (0..128 * 64_usize)
                    .flat_map(|i| {
                        let striped = shown && i % 128 < width;
                        let grey = if !striped {
                            100
                        } else if (i / 128 / 4) % 2 == light {
                            180
                        } else {
                            60
                        };
                        [grey; 3]
                    })
                    .collect();
                let timestamp = Timestamp {
                    pts: number - 1,
                    time_base,
                };
                Frame::new(format, timestamp, Pixels::PackedRgb(rgb)).unwrap()
            })
            .collect()
    }

    /// How far the pattern bounds are behind the frames depends on the threads. The replay from
    /// memory once read a frame before its bounds had said that it needs the detailed measurement,
    /// and the frame then kept the motion of the frame before it. In the clip of one swap no other
    /// frame fails, and the video passed.
    #[test]
    fn late_pattern_bounds_give_the_result_of_the_detailed_measurement() {
        let one_swap = stripes_that_swap_once(40, 65, 83);
        let turning = crate::analysis::plain::varied::turning(2, 150).frames;
        for (rules, frames) in [
            (&[OFCOM_ANNEX_1][..], &one_swap),
            (&RULE_SETS, &one_swap),
            (&[OFCOM_ANNEX_1], &turning),
        ] {
            let format = *frames[0].format();
            let mut detailed = Analyzer::new(rules, ViewingCondition::Default, format).unwrap();
            for frame in frames {
                detailed.push(frame).unwrap();
            }
            let expected = detailed.finish().unwrap();
            for (rules, result) in rules.iter().zip(&expected.results) {
                let fails = result.verdict == Verdict::Fail;
                assert_eq!(fails, rules.pattern.is_some(), "{}", rules.short_name);
            }
            for behind in 0..80 {
                let found = with_late_bounds(rules, frames, behind);
                assert_eq!(found, expected, "{behind} frames behind");
            }
        }
    }

    #[test]
    fn replay_includes_the_first_picture_of_a_textured_hold() {
        let format = FrameFormat {
            width: 120,
            height: 360,
            ..*pictures(false)[0].format()
        };
        let time_base = TimeBase::new(1, 2).unwrap();
        // The grain from tests/pattern/textured.rs breaks the ordinary scan chains.
        // A repeat reveals a stationary pattern starting in the preceding picture.
        let stripes: Vec<_> = (0..120 * 360_u32)
            .flat_map(|i| {
                let (x, y) = (i % 120, i / 120);
                let mut bits = (x + y * 640 + 37).wrapping_mul(0x7feb_352d);
                bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
                let level = match ((x / 10).is_multiple_of(2), bits >> 31 != 0) {
                    (true, true) => 255,
                    (true, false) => 190,
                    (false, true) => 100,
                    (false, false) => 0,
                };
                [level; 3]
            })
            .collect();
        let frames: Vec<_> = (0..5)
            .map(|pts| {
                let rgb = if pts == 2 {
                    vec![0; stripes.len()]
                } else {
                    stripes.clone()
                };
                Frame::new(format, Timestamp { pts, time_base }, Pixels::PackedRgb(rgb)).unwrap()
            })
            .collect();
        let rules = [OFCOM_ANNEX_1];
        let mut direct = Analyzer::new(&rules, ViewingCondition::Default, format).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        let expected = direct.finish().unwrap();
        let spans = |analysis: &Analysis| {
            analysis.results[0]
                .pattern
                .as_ref()
                .unwrap()
                .failures
                .iter()
                .map(|f| (f.onset.frame, f.start.frame, f.end.frame))
                .collect::<Vec<_>>()
        };
        assert_eq!(spans(&expected), [(0, 0, 1), (3, 3, 4)]);
        for threads in [4, 16] {
            let mut parallel = ParallelAnalyzer::new(
                &rules,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(threads).unwrap(),
                true,
                1 << 24,
            )
            .unwrap();
            if threads == 4 {
                source(&mut parallel, &frames);
                for (first, last) in parallel.replay_stretches(None) {
                    for position in first..=last {
                        parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                    }
                }
            } else {
                parallel.keep_recent(1 << 24);
                parallel
                    .feed_with_pictures(
                        |offer| {
                            for (i, frame) in frames.iter().enumerate() {
                                let next = frames.get(i + 1).map(Frame::timestamp);
                                assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                            }
                        },
                        |_, _| {},
                    )
                    .unwrap();
                let mut edges = Vec::new();
                parallel.replay_recent(None, |position, _| edges.push(position));
                assert_eq!(edges, [0, 1, 3, 4]);
            }
            let actual = parallel.finish(None).unwrap().unwrap();
            assert_eq!(spans(&actual), spans(&expected));
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn replay_of_empty_maps_then_a_held_panel_matches_direct_analysis() {
        use crate::rule_set::RULE_SETS;
        let format = *pictures(true)[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        for repeats in [false, true] {
            let frames: Vec<_> = (0..48)
                .map(|n| {
                    let edge = if repeats { n / 2 } else { n };
                    let rgb = (0..128 * 64)
                        .flat_map(|i| {
                            let white = if n < 10 {
                                i % 128 < 30 + edge
                            } else {
                                i % 128 / 4 % 2 == 0
                            };
                            [if white { 255 } else { 0 }; 3]
                        })
                        .collect();
                    Frame::new(
                        format,
                        Timestamp { pts: n, time_base },
                        Pixels::PackedRgb(rgb),
                    )
                    .unwrap()
                })
                .collect();
            let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).unwrap();
            for frame in &frames {
                direct.push(frame).unwrap();
            }
            let mut replay = ParallelAnalyzer::new(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(6).unwrap(),
                true,
                1 << 24,
            )
            .unwrap();
            source(&mut replay, &frames);
            let stretches = replay.replay_stretches(None);
            assert_eq!(stretches.first().map(|s| s.0), Some(0));
            for (first, last) in stretches {
                for position in first..=last {
                    replay.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            assert_eq!(
                replay.finish(None).unwrap().unwrap(),
                direct.finish().unwrap()
            );
        }
    }

    #[test]
    fn separate_feeds_share_the_same_saved_picture_budget() {
        let format = *pictures(false)[0].format();
        let bytes = 6 * u64::from(format.width) * u64::from(format.height);
        let mut analysis = ParallelAnalyzer::new(
            &RULES,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(12).unwrap(),
            true,
            3 * bytes,
        )
        .unwrap();
        let time_base = TimeBase::new(1, 24).unwrap();
        for part in 0..5 {
            let frames: Vec<_> = (0..60)
                .map(|n| {
                    let bright = n < 30 && n % 2 == 0;
                    let rgb = vec![if bright { 255 } else { 0 }; 128 * 64 * 3];
                    Frame::new(
                        format,
                        Timestamp {
                            pts: i64::from(part * 60 + n),
                            time_base,
                        },
                        Pixels::PackedRgb(rgb),
                    )
                    .unwrap()
                })
                .collect();
            source(&mut analysis, &frames);
        }
        let saved = analysis.take_pictures();
        assert!(!saved.is_empty());
        assert!(
            saved.len() <= 3,
            "{} pictures exceed the budget",
            saved.len()
        );
    }

    #[test]
    fn the_default_options_measure_the_whole_video_and_keep_no_pictures() {
        let frames = pictures(false);
        let format = *frames[0].format();
        let mut plain = Analyzer::new(&RULES, ViewingCondition::Default, format).unwrap();
        for frame in &frames {
            plain.push(frame).unwrap();
        }
        let mut analysis = ParallelAnalyzer::with_options(
            &RULES,
            ViewingCondition::Default,
            format,
            ParallelOptions::default(),
        )
        .unwrap();
        assert!(!analysis.uses_bounds_pass());
        assert_eq!(analysis.recent_budget(), 0);
        source(&mut analysis, &frames);
        assert!(analysis.take_pictures().is_empty());
        assert_eq!(
            analysis.finish(None).unwrap().unwrap(),
            plain.finish().unwrap()
        );
    }

    #[test]
    fn a_time_range_measures_patterns_in_detail_although_bounds_are_asked_for() {
        use crate::time_range::Seconds;
        use core::num::NonZeroU64;
        let format = *pictures(false)[0].format();
        let end = Seconds::new(45, NonZeroU64::new(100).unwrap());
        let options = ParallelOptions {
            time_range: Some(TimeRange::new(Seconds::ZERO, Some(end)).unwrap()),
            threads: NonZeroUsize::new(12).unwrap(),
            pattern_bounds: true,
            ..ParallelOptions::default()
        };
        let mut analysis =
            ParallelAnalyzer::with_options(&RULES, ViewingCondition::Default, format, options)
                .unwrap();
        assert!(!analysis.uses_bounds_pass());
        let time_base = TimeBase::new(1, 10).unwrap();
        let frames: Vec<_> = [0, 2, 4, 6]
            .into_iter()
            .map(|pts| {
                Frame::new(
                    format,
                    Timestamp { pts, time_base },
                    Pixels::PackedRgb(vec![0; 128 * 64 * 3]),
                )
                .unwrap()
            })
            .collect();
        source(&mut analysis, &frames);
        assert!(analysis.finish(None).unwrap().is_some());
    }

    #[test]
    fn separately_mature_and_short_stripes_certify_a_large_mapped_area() {
        let format = FrameFormat {
            width: 256,
            height: 128,
            ..*pictures(false)[0].format()
        };
        let time_base = TimeBase::new(1, 24).unwrap();
        let frames = |first_panel: usize| -> Vec<Frame> {
            (0usize..25)
                .map(|n| {
                    let mut rgb = Vec::new();
                    for y in 0..128 {
                        for x in 0..256 {
                            let panel = n < 23
                                && ((n >= first_panel && (8..60).contains(&x))
                                    || (n >= 20 && (145..197).contains(&x)));
                            let v = if panel && (x / 3) % 2 == 0 {
                                255
                            } else if x == 254 && y == 0 {
                                u16::try_from(n).unwrap()
                            } else {
                                0
                            };
                            rgb.extend([v; 3]);
                        }
                    }
                    Frame::new(
                        format,
                        Timestamp {
                            pts: i64::try_from(n).unwrap(),
                            time_base,
                        },
                        Pixels::PackedRgb(rgb),
                    )
                    .unwrap()
                })
                .collect()
        };
        let detailed = |frames: &[Frame]| {
            let mut direct = Analyzer::new(&RULES, ViewingCondition::Default, format).unwrap();
            for frame in frames {
                direct.push(frame).unwrap();
            }
            direct.finish().unwrap()
        };
        let warning_frames = frames(20);
        let control = detailed(&warning_frames);
        assert!(
            control
                .results
                .iter()
                .any(|r| r.pattern.as_ref().is_some_and(|p| !p.warnings.is_empty())),
            "simultaneous young panels reach the warning limit"
        );
        let frames = frames(0);
        let direct = detailed(&frames);
        for threads in [4, 12, 24] {
            assert_eq!(
                grouped(&warning_frames, threads)
                    .finish(None)
                    .unwrap()
                    .expect("the exact young area gives the complete short-pattern warning"),
                control
            );
            let analysis = grouped(&frames, threads);
            assert!(analysis.resolved());
            assert_eq!(analysis.finish(None).unwrap().unwrap(), direct);
        }
    }

    #[test]
    fn feed_with_arc_pictures_dispatches_each_flash_start_at_most_once() {
        let frames = pictures(false);
        let mut analysis = ParallelAnalyzer::new(
            &RULES,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).unwrap(),
            true,
            1 << 24,
        )
        .unwrap();
        let mut dispatched = Vec::new();
        analysis
            .feed_with_arc_pictures(
                |offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                },
                |position, frame| {
                    assert_eq!(*frame, frames[usize::try_from(position).unwrap()]);
                    dispatched.push(position);
                },
            )
            .unwrap();
        assert_ne!(dispatched, Vec::<u64>::new());
        let unique: HashSet<u64> = dispatched.iter().copied().collect();
        assert_eq!(
            dispatched.len(),
            unique.len(),
            "each flash start position must be dispatched to sink at most once: {dispatched:?}"
        );
    }

    #[test]
    fn feed_with_arc_pictures_hands_out_the_first_and_the_last_frame_of_each_flash_failure() {
        // Flashes, a still stretch that closes their failure, and flashes up to the last frame.
        let flashing = pictures(false);
        let frames: Vec<Frame> = (0..110_i64)
            .map(|pts| {
                let shown = if (30..70).contains(&pts) { 0 } else { pts % 2 };
                let picture = &flashing[usize::try_from(shown).unwrap()];
                let mut at = picture.timestamp();
                at.pts = pts;
                Frame::new(*picture.format(), at, picture.pixels().clone()).unwrap()
            })
            .collect();
        let mut direct =
            Analyzer::new(&RULES, ViewingCondition::Default, *frames[0].format()).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        let edges: BTreeSet<u64> = direct
            .finish()
            .unwrap()
            .results
            .iter()
            .flat_map(|result| &result.failures)
            .flat_map(|failure| [failure.start.frame, failure.end.frame])
            .collect();
        assert!(
            edges.contains(&109),
            "a failure lasts to the end: {edges:?}"
        );
        assert!(
            edges.len() >= 4,
            "two failures of several frames: {edges:?}"
        );
        for threads in [4, 24] {
            let mut analysis = ParallelAnalyzer::new(
                &RULES,
                ViewingCondition::Default,
                *frames[0].format(),
                NonZeroUsize::new(threads).unwrap(),
                true,
                1 << 24,
            )
            .unwrap();
            let mut handed_out = BTreeSet::new();
            analysis
                .feed_with_arc_pictures(
                    |offer| {
                        for (index, frame) in frames.iter().enumerate() {
                            let next = frames.get(index + 1).map(Frame::timestamp);
                            assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                        }
                    },
                    |position, frame| {
                        assert_eq!(*frame, frames[usize::try_from(position).unwrap()]);
                        handed_out.insert(position);
                    },
                )
                .unwrap();
            assert!(
                handed_out.is_superset(&edges),
                "{threads} threads: failures at {edges:?}, frames handed out {handed_out:?}"
            );
            assert!(
                handed_out.len() < 12,
                "only frames at an edge of a failure are handed out: {handed_out:?}"
            );
        }
    }

    #[test]
    fn a_replay_one_stretch_after_the_other_settles_after_the_buffers_are_released() {
        let frames = pictures(true);
        let format = *frames[0].format();
        for rules in [&crate::rule_set::RULE_SETS[..], &[OFCOM_ANNEX_1]] {
            let mut plain = Analyzer::new(rules, ViewingCondition::Default, format).unwrap();
            for frame in &frames {
                plain.push(frame).unwrap();
            }
            let options = ParallelOptions {
                threads: NonZeroUsize::new(4).unwrap(),
                pattern_bounds: true,
                queue_capacity: 4,
                pattern_queue: Some(8),
                batch_frames: Some(4),
                ..ParallelOptions::default()
            };
            let mut parallel =
                ParallelAnalyzer::with_options(rules, ViewingCondition::Default, format, options)
                    .unwrap();
            source(&mut parallel, &frames);
            parallel.replay_recent(None, |_, _| {});
            parallel.allow_retry();
            assert!(parallel.release_pass1_buffers_if_ready());
            let mut stretches = parallel.replay_stretches(None);
            assert_ne!(stretches, [] as [(u64, u64); 0], "nothing to read again");
            while !stretches.is_empty() {
                for position in stretches.into_iter().flat_map(|(first, last)| first..=last) {
                    parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                    if parallel.replay_needs_retry() {
                        break;
                    }
                }
                stretches = parallel.retry_stretches();
            }
            let analysis = parallel.finish(None).unwrap();
            let analysis = analysis.expect("the patterns are settled without a full analysis");
            assert_eq!(analysis, plain.finish().unwrap());
        }
    }

    #[test]
    fn replay_parallel_with_pictures_captures_same_pattern_starts_as_sequential_replay() {
        let frames = pictures(true);
        let format = *frames[0].format();
        let rules = [OFCOM_ANNEX_1];

        // Sequential replay reference (disable retained window so replay actually runs).
        let mut seq = ParallelAnalyzer::new(
            &rules,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).unwrap(),
            true,
            0,
        )
        .unwrap();
        seq.feed(|offer| {
            for (index, frame) in frames.iter().enumerate() {
                let next = frames.get(index + 1).map(Frame::timestamp);
                assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .unwrap();
        let stretches = seq.replay_stretches(None);
        assert!(!stretches.is_empty(), "expected pattern replay stretches");
        let mut seq_captured = std::collections::BTreeSet::new();
        for &(first, last) in &stretches {
            let mut prev: Option<u64> = None;
            for pos in first..=last {
                seq.replay(pos, &frames[usize::try_from(pos).unwrap()]);
                if let Some(before) = prev.take()
                    && seq.pattern_started_at(before)
                {
                    seq_captured.insert(before);
                }
                if pos == last && seq.pattern_started_at(pos) {
                    seq_captured.insert(pos);
                }
                prev = Some(pos);
            }
        }
        assert!(
            !seq_captured.is_empty(),
            "striped clip must open at least one pattern failure start"
        );
        let expected = seq.finish(None).unwrap().expect("seq settled");

        // Parallel replay with picture capture callback.
        let mut par = ParallelAnalyzer::new(
            &rules,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).unwrap(),
            true,
            0,
        )
        .unwrap();
        par.feed(|offer| {
            for (index, frame) in frames.iter().enumerate() {
                let next = frames.get(index + 1).map(Frame::timestamp);
                assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .unwrap();
        let par_captured = std::sync::Mutex::new(std::collections::BTreeSet::new());
        let handled = par.replay_parallel_with_pictures(
            None,
            2,
            || (),
            |(), first, last, _, need_frame, emit| {
                for pos in first..=last {
                    let item =
                        need_frame(pos).then(|| frames[usize::try_from(pos).unwrap()].clone());
                    if !emit(pos, item) {
                        break;
                    }
                }
            },
            |pos, frame| {
                assert_eq!(*frame, frames[usize::try_from(pos).unwrap()]);
                par_captured.lock().unwrap().insert(pos);
            },
        );
        assert!(
            handled,
            "replay_parallel_with_pictures should handle stretches"
        );
        // Parallel replay released Pass-1 buffers internally; an empty feed and finish must still
        // work, while offering another frame must fail with Pass1BuffersReleased.
        assert_eq!(par.feed(|_| ()), Ok(()));
        let after_replay = par.feed(|offer| offer(frames[0].clone(), None));
        assert!(
            matches!(after_replay, Err(AnalysisError::Pass1BuffersReleased)),
            "offering a frame after replay_parallel_with_pictures must return Pass1BuffersReleased, got {after_replay:?}"
        );
        let actual = par.finish(None).unwrap().expect("par settled");
        assert_eq!(actual, expected);
        let par_captured = par_captured.into_inner().unwrap();
        assert!(
            seq_captured.is_subset(&par_captured),
            "the parallel replay hands out every start: {seq_captured:?}, {par_captured:?}"
        );
    }

    /// `count` frames at 24 per second and `bit_depth`, with stripes where `striped` says so and
    /// grey elsewhere.
    fn striped_where(count: u32, bit_depth: u8, striped: impl Fn(u32) -> bool) -> Vec<Frame> {
        let template = pictures(true).remove(0);
        let format = FrameFormat {
            bit_depth: BitDepth::new(bit_depth).unwrap(),
            ..*template.format()
        };
        let white = u16::try_from((1_u32 << bit_depth) - 1).unwrap();
        let time_base = TimeBase::new(1, 24).unwrap();
        (0..count)
            .map(|n| {
                let rgb = (0..128 * 64)
                    .flat_map(|i| match (striped(n), (i % 128 / 4) % 2 == 0) {
                        (true, true) => [white; 3],
                        (true, false) => [0; 3],
                        (false, _) => [white / 2; 3],
                    })
                    .collect();
                let at = Timestamp {
                    pts: i64::from(n),
                    time_base,
                };
                Frame::new(format, at, Pixels::PackedRgb(rgb)).unwrap()
            })
            .collect()
    }

    /// The first and the last frame of each pattern failure of the one rule set in `found`.
    fn pattern_edges(found: &Analysis) -> BTreeSet<u64> {
        let failures = &found.results[0].pattern.as_ref().unwrap().failures;
        failures
            .iter()
            .flat_map(|failure| [failure.start.frame, failure.end.frame])
            .collect()
    }

    #[test]
    fn a_replay_from_memory_hands_out_the_first_and_the_last_frame_of_each_pattern_failure() {
        // Eight bits are replayed in batches, and a frame that no batch takes on its own. Ten bits
        // are replayed one frame at a time.
        for (bit_depth, last) in [(8, 62), (8, 63), (8, 64), (10, 63)] {
            let frames = striped_where(120, bit_depth, |n| (1..=last).contains(&n));
            let mut analysis = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1],
                ViewingCondition::Default,
                *frames[0].format(),
                NonZeroUsize::new(8).unwrap(),
                true,
                0,
            )
            .unwrap();
            analysis.keep_recent(1 << 26);
            let mut handed_out = BTreeSet::new();
            let mut hand_out = |position: u64, frame: &Frame| {
                assert_eq!(*frame, frames[usize::try_from(position).unwrap()]);
                handed_out.insert(position);
            };
            analysis
                .feed_with_pictures(
                    |offer| {
                        for (index, frame) in frames.iter().enumerate() {
                            let next = frames.get(index + 1).map(Frame::timestamp);
                            assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                        }
                    },
                    &mut hand_out,
                )
                .unwrap();
            analysis.replay_recent(None, &mut hand_out);
            assert!(
                analysis.replay_stretches(None).is_empty(),
                "every stretch is replayed from memory"
            );
            let edges = pattern_edges(&analysis.finish(None).unwrap().expect("a settled analysis"));
            assert!(edges.len() >= 2, "a failure of several frames: {edges:?}");
            assert!(
                handed_out.is_superset(&edges),
                "{bit_depth} bits, stripes to {last}: failures at {edges:?}, frames handed out \
                 {handed_out:?}"
            );
        }
    }

    #[test]
    fn a_parallel_replay_hands_out_the_first_and_the_last_frame_of_each_pattern_failure() {
        // A failure that lasts to the end of the video, one that ends before it, and two that one
        // stretch holds.
        for frames in [
            pictures(true),
            striped_where(60, 8, |n| n < 30),
            striped_where(90, 8, |n| n < 30 || (40..70).contains(&n)),
        ] {
            let mut analysis = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1],
                ViewingCondition::Default,
                *frames[0].format(),
                NonZeroUsize::new(8).unwrap(),
                true,
                0,
            )
            .unwrap();
            analysis
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .unwrap();
            let handed_out = std::sync::Mutex::new(BTreeSet::new());
            let handled = analysis.replay_parallel_with_pictures(
                None,
                2,
                || (),
                |(), first, last, _, need_frame, emit| {
                    for position in first..=last {
                        let frame = &frames[usize::try_from(position).unwrap()];
                        if !emit(position, need_frame(position).then(|| frame.clone())) {
                            break;
                        }
                    }
                },
                |position, frame| {
                    assert_eq!(*frame, frames[usize::try_from(position).unwrap()]);
                    handed_out.lock().unwrap().insert(position);
                },
            );
            assert!(handled, "the parallel replay reads every stretch");
            let found = analysis.finish(None).unwrap().expect("a settled analysis");
            let edges = pattern_edges(&found);
            assert!(edges.len() >= 2, "a failure of several frames: {edges:?}");
            let handed_out = handed_out.into_inner().unwrap();
            assert!(
                handed_out.is_superset(&edges),
                "failures at {edges:?}, frames handed out {handed_out:?}"
            );
            assert!(
                handed_out.len() <= edges.len() + 2,
                "few other frames are handed out: {handed_out:?}, failures at {edges:?}"
            );
        }
    }

    #[test]
    fn two_thread_fp_worker_preserves_exact_fingerprint_order() {
        // Unit check of even/odd interleaving for empty, odd, and even lengths.
        let mut merged = Vec::new();
        merge_even_odd_fingerprints(&mut merged, &[], &[]);
        assert_eq!(merged, Vec::<u64>::new());

        merge_even_odd_fingerprints(&mut merged, &[10, 30, 50], &[20, 40]);
        assert_eq!(merged, [10, 20, 30, 40, 50]);

        merged.clear();
        merge_even_odd_fingerprints(&mut merged, &[1, 3, 5, 7], &[2, 4, 6, 8]);
        assert_eq!(merged, [1, 2, 3, 4, 5, 6, 7, 8]);

        // End-to-end check on both odd and even frame counts via ParallelAnalyzer::feed.
        let format = FrameFormat {
            width: 64,
            height: 32,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 25).unwrap();
        for &count in &[37_usize, 40_usize] {
            let frames: Vec<Frame> = (0..count)
                .map(|idx| {
                    let v = u8::try_from((idx * 17 + 16) % 235).unwrap();
                    let y = vec![v; 64 * 32];
                    let cb = vec![128_u8.wrapping_add(u8::try_from(idx % 60).unwrap()); 32 * 16];
                    let cr = vec![128_u8.wrapping_sub(u8::try_from(idx % 60).unwrap()); 32 * 16];
                    Frame::new(
                        format,
                        Timestamp {
                            pts: i64::try_from(idx).unwrap(),
                            time_base,
                        },
                        Pixels::PlanarYCbCr8 {
                            subsampling: crate::frame::ChromaSubsampling::Cs420,
                            y,
                            cb,
                            cr,
                        },
                    )
                    .unwrap()
                })
                .collect();
            let mut par = ParallelAnalyzer::new(
                &RULES,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).unwrap(),
                true,
                0,
            )
            .unwrap();
            par.feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .unwrap();
            let expected: Vec<u64> = frames
                .iter()
                .map(|f| fingerprint_frame(par.replay_key, f))
                .collect();
            assert_eq!(
                par.fingerprints, expected,
                "2-thread fp_worker must preserve exact fingerprint order for {count} frames"
            );
        }
    }

    #[test]
    fn queue_capacity_clamps_and_fingerprint_covers_timestamp_and_format() {
        let format = FrameFormat {
            width: 64,
            height: 32,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut par = ParallelAnalyzer::new(
            &RULES,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).unwrap(),
            true,
            0,
        )
        .unwrap();
        assert_eq!(par.queue_capacity, QUEUE);
        par.set_queue_capacity(0);
        assert_eq!(par.queue_capacity, 1);
        par.set_queue_capacity(512);
        assert_eq!(par.queue_capacity, QUEUE_LARGE);
        par.set_queue_capacity(24);
        assert_eq!(par.queue_capacity, 24);

        let pixels = Pixels::PlanarYCbCr8 {
            subsampling: crate::frame::ChromaSubsampling::Cs420,
            y: vec![64; 64 * 32],
            cb: vec![128; 32 * 16],
            cr: vec![128; 32 * 16],
        };
        let ts = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        };
        let base = Frame::new(format, ts, pixels.clone()).unwrap();
        let altered_pts = Frame::new(format, Timestamp { pts: 1, ..ts }, pixels.clone()).unwrap();
        let altered_tb = Frame::new(
            format,
            Timestamp {
                pts: 0,
                time_base: TimeBase::new(1, 50).unwrap(),
            },
            pixels.clone(),
        )
        .unwrap();
        let mut altered_fmt = format;
        altered_fmt.colour.range = Range::Full;
        let altered_fmt_frame = Frame::new(altered_fmt, ts, pixels).unwrap();
        let fp_base = fingerprint_frame(par.replay_key, &base);
        assert_ne!(fp_base, fingerprint_frame(par.replay_key, &altered_pts));
        assert_ne!(fp_base, fingerprint_frame(par.replay_key, &altered_tb));
        assert_ne!(
            fp_base,
            fingerprint_frame(par.replay_key, &altered_fmt_frame)
        );
    }

    #[test]
    fn release_flash_on_feed_end_clears_after_one_feed_call() {
        use crate::analysis::Verdict;

        let format = *pictures(false)[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        let make_frame = |pts: i64, bright: bool| {
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PackedRgb(vec![if bright { 255 } else { 0 }; 128 * 64 * 3]),
            )
            .unwrap()
        };
        // An empty feed consumes the one-shot flag without tearing down flash state. Feeds 2 and 3
        // supply 5 flashing frames each (5 alone pass; 10 together fail), so the verdict itself
        // flips if the flag survived the empty feed and tore down flash state after Feed 2.
        let feed2: Vec<Frame> = (0..5).map(|p| make_frame(p, p % 2 == 0)).collect();
        let feed3: Vec<Frame> = (5..10).map(|p| make_frame(p, p % 2 == 0)).collect();
        let all: Vec<Frame> = feed2.iter().chain(&feed3).cloned().collect();

        let mut plain_half =
            Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, format).unwrap();
        for frame in &feed2 {
            plain_half.push(frame).unwrap();
        }
        assert_eq!(
            plain_half.finish().unwrap().results[0].verdict,
            Verdict::Pass
        );

        let mut plain = Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, format).unwrap();
        for frame in &all {
            plain.push(frame).unwrap();
        }
        let expected = plain.finish().unwrap();
        assert_eq!(expected.results[0].verdict, Verdict::Fail);

        let mut parallel = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).unwrap(),
            true,
            0,
        )
        .unwrap();
        parallel.release_flash_on_feed_end();
        parallel.feed(|_| {}).unwrap();
        assert!(
            !parallel.release_flash_on_feed_end,
            "release_flash_on_feed_end must reset after the feed call that consumed it"
        );
        source(&mut parallel, &feed2);
        source(&mut parallel, &feed3);
        for (first, last) in parallel.replay_stretches(None) {
            for pos in first..=last {
                parallel.replay(pos, &all[usize::try_from(pos).unwrap()]);
            }
        }
        let got = parallel.finish(None).unwrap().expect("resolved");
        assert_eq!(got.results[0].verdict, Verdict::Fail);
        assert_eq!(got, expected);

        // An armed empty feed between two non-empty feeds must not release buffers or block the
        // following feed either.
        let mut between = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).unwrap(),
            true,
            0,
        )
        .unwrap();
        source(&mut between, &feed2);
        between.release_flash_on_feed_end();
        between.feed(|_| {}).unwrap();
        assert!(!between.release_flash_on_feed_end);
        source(&mut between, &feed3);
        for (first, last) in between.replay_stretches(None) {
            for pos in first..=last {
                between.replay(pos, &all[usize::try_from(pos).unwrap()]);
            }
        }
        assert_eq!(between.finish(None).unwrap().expect("resolved"), expected);
    }

    #[test]
    fn release_flash_on_feed_end_direct_path_enforces_mark() {
        use crate::analysis::Verdict;

        let format = *pictures(false)[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        let make_frame = |pts: i64, bright: bool| {
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PackedRgb(vec![if bright { 255 } else { 0 }; 128 * 64 * 3]),
            )
            .unwrap()
        };
        let feed2: Vec<Frame> = (0..5).map(|p| make_frame(p, p % 2 == 0)).collect();
        let feed3: Vec<Frame> = (5..10).map(|p| make_frame(p, p % 2 == 0)).collect();
        let all: Vec<Frame> = feed2.iter().chain(&feed3).cloned().collect();

        let mut plain = Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, format).unwrap();
        for frame in &all {
            plain.push(frame).unwrap();
        }
        let expected = plain.finish().unwrap();

        // Direct path (ParallelOptions::default(), single thread without pattern bounds): an armed
        // empty feed between two non-empty feeds must succeed, while offering frames after an
        // armed non-empty feed must return Pass1BuffersReleased.
        let mut direct_between = ParallelAnalyzer::with_options(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            format,
            ParallelOptions::default(),
        )
        .unwrap();
        source(&mut direct_between, &feed2);
        direct_between.release_flash_on_feed_end();
        direct_between.feed(|_| {}).unwrap();
        source(&mut direct_between, &feed3);
        assert_eq!(
            direct_between.finish(None).unwrap().expect("resolved"),
            expected
        );

        let mut direct_reject = ParallelAnalyzer::with_options(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            format,
            ParallelOptions::default(),
        )
        .unwrap();
        direct_reject.release_flash_on_feed_end();
        source(&mut direct_reject, &feed2);
        direct_reject.feed(|_| {}).unwrap();
        let mut offer_err = None;
        let feed_res = direct_reject.feed(|offer| {
            for (i, frame) in feed3.iter().enumerate() {
                let next = feed3.get(i + 1).map(Frame::timestamp);
                if let Err(err) = offer(frame.clone(), next) {
                    offer_err = Some(err);
                    break;
                }
            }
        });
        assert_eq!(offer_err, Some(AnalysisError::Pass1BuffersReleased));
        assert_eq!(feed_res, Err(AnalysisError::Pass1BuffersReleased));
        assert_eq!(
            direct_reject
                .finish(None)
                .unwrap()
                .expect("resolved")
                .results[0]
                .verdict,
            Verdict::Pass
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "covers all three public Pass-1 buffer release methods with 5+5 flashing frames, empty feeds, and post-release replay"
    )]
    fn feeding_after_pass1_buffer_release_returns_error_for_every_release_way() {
        use crate::analysis::Verdict;

        let format = *pictures(false)[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        let make_flash = |pts: i64| {
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PackedRgb(vec![if pts % 2 == 0 { 255 } else { 0 }; 128 * 64 * 3]),
            )
            .unwrap()
        };
        let first_five: Vec<Frame> = (0..5).map(make_flash).collect();
        let second_five: Vec<Frame> = (5..10).map(make_flash).collect();
        let all_ten: Vec<Frame> = first_five.iter().chain(&second_five).cloned().collect();

        let mut plain_five =
            Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, format).unwrap();
        for frame in &first_five {
            plain_five.push(frame).unwrap();
        }
        let expected_five = plain_five.finish().unwrap();
        assert_eq!(expected_five.results[0].verdict, Verdict::Pass);

        let mut plain_ten =
            Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, format).unwrap();
        for frame in &all_ten {
            plain_ten.push(frame).unwrap();
        }
        assert_eq!(
            plain_ten.finish().unwrap().results[0].verdict,
            Verdict::Fail
        );

        // Ways 0 and 1: `release_flash_on_feed_end` and `release_pass1_flash_buffers` on 5 + 5
        // flashing frames (where 5 alone pass and 10 together fail).
        for way in 0..2_u8 {
            let mut parallel = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1],
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).unwrap(),
                true,
                1 << 20,
            )
            .unwrap();
            if way == 0 {
                parallel.release_flash_on_feed_end();
            } else {
                parallel.keep_recent(1 << 20);
            }
            source(&mut parallel, &first_five);
            if way == 1 {
                assert!(parallel.release_pass1_flash_buffers());
            }
            parallel.feed(|_| {}).unwrap();
            let mut offer_err = None;
            let feed_res = parallel.feed(|offer| {
                for (i, frame) in second_five.iter().enumerate() {
                    let next = second_five.get(i + 1).map(Frame::timestamp);
                    if let Err(err) = offer(frame.clone(), next) {
                        offer_err = Some(err);
                        break;
                    }
                }
            });
            assert_eq!(offer_err, Some(AnalysisError::Pass1BuffersReleased));
            assert_eq!(feed_res, Err(AnalysisError::Pass1BuffersReleased));
            parallel.replay_recent(None, |_, _| {});
            for (first, last) in parallel.replay_stretches(None) {
                for pos in first..=last {
                    parallel.replay(pos, &first_five[usize::try_from(pos).unwrap()]);
                }
            }
            assert_eq!(
                parallel.finish(None).unwrap().expect("resolved"),
                expected_five
            );
        }

        // Way 2: `release_pass1_buffers_if_ready` with a pending pattern replay stretch.
        let striped = pictures(true);
        let prefix = &striped[..25];
        let suffix = &striped[25..];
        let mut plain_prefix = Analyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *striped[0].format(),
        )
        .unwrap();
        for frame in prefix {
            plain_prefix.push(frame).unwrap();
        }
        let expected_prefix = plain_prefix.finish().unwrap();

        let mut parallel = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *striped[0].format(),
            NonZeroUsize::new(4).unwrap(),
            true,
            0,
        )
        .unwrap();
        source(&mut parallel, prefix);
        assert!(parallel.release_pass1_buffers_if_ready());
        parallel.feed(|_| {}).unwrap();
        let mut offer_err = None;
        let feed_res = parallel.feed(|offer| {
            for (i, frame) in suffix.iter().enumerate() {
                let next = suffix.get(i + 1).map(Frame::timestamp);
                if let Err(err) = offer(frame.clone(), next) {
                    offer_err = Some(err);
                    break;
                }
            }
        });
        assert_eq!(offer_err, Some(AnalysisError::Pass1BuffersReleased));
        assert_eq!(feed_res, Err(AnalysisError::Pass1BuffersReleased));
        for (first, last) in parallel.replay_stretches(None) {
            for pos in first..=last {
                parallel.replay(pos, &prefix[usize::try_from(pos).unwrap()]);
            }
        }
        assert_eq!(
            parallel.finish(None).unwrap().expect("resolved"),
            expected_prefix
        );

        // Way 3: `replay_parallel(None, 2, ...)` returning `true` releases Pass-1 buffers
        // internally; offering more frames afterwards must return Pass1BuffersReleased.
        let mut parallel = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *striped[0].format(),
            NonZeroUsize::new(4).unwrap(),
            true,
            0,
        )
        .unwrap();
        source(&mut parallel, prefix);
        let handled = parallel.replay_parallel(
            None,
            2,
            || (),
            |(), first, last, _, need_frame, emit| {
                for pos in first..=last {
                    let item =
                        need_frame(pos).then(|| prefix[usize::try_from(pos).unwrap()].clone());
                    if !emit(pos, item) {
                        break;
                    }
                }
            },
        );
        assert!(handled, "replay_parallel must handle the striped stretch");
        parallel.feed(|_| {}).unwrap();
        let mut offer_err = None;
        let feed_res = parallel.feed(|offer| {
            for (i, frame) in suffix.iter().enumerate() {
                let next = suffix.get(i + 1).map(Frame::timestamp);
                if let Err(err) = offer(frame.clone(), next) {
                    offer_err = Some(err);
                    break;
                }
            }
        });
        assert_eq!(offer_err, Some(AnalysisError::Pass1BuffersReleased));
        assert_eq!(feed_res, Err(AnalysisError::Pass1BuffersReleased));
        assert_eq!(
            parallel.finish(None).unwrap().expect("resolved"),
            expected_prefix
        );

        // Way 4: deferred red-share planning ends Pass 1 too (`replay_stretches`,
        // `replay_parallel` returning `false`, and `release_pass1_buffers_if_ready` returning
        // `false`). Ofcom on 8-bit video with a grey first half and saturated red flashes in the
        // second half fails when analysed together; calling `replay_stretches(None)` in between
        // must make offering the second half fail with Pass1BuffersReleased instead of silently
        // skipping red detection and returning Pass.
        let sdr_format = FrameFormat {
            colour: ColourDescription {
                transfer: Transfer::SdrVideo,
                ..format.colour
            },
            ..format
        };
        let grey_half: Vec<Frame> = (0..12_i64)
            .map(|pts| {
                let rgb = vec![128_u16; 128 * 64 * 3];
                Frame::new(
                    sdr_format,
                    Timestamp { pts, time_base },
                    Pixels::PackedRgb(rgb),
                )
                .unwrap()
            })
            .collect();
        let red_flash_half: Vec<Frame> = (12..24_i64)
            .map(|pts| {
                let pixel = if pts % 2 == 0 {
                    [255_u16, 0, 0]
                } else {
                    [0_u16, 0, 0]
                };
                let rgb: Vec<u16> = (0..128 * 64).flat_map(|_| pixel).collect();
                Frame::new(
                    sdr_format,
                    Timestamp { pts, time_base },
                    Pixels::PackedRgb(rgb),
                )
                .unwrap()
            })
            .collect();
        let mut plain_grey_then_red =
            Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, sdr_format).unwrap();
        for frame in grey_half.iter().chain(red_flash_half.iter()) {
            plain_grey_then_red.push(frame).unwrap();
        }
        assert_eq!(
            plain_grey_then_red.finish().unwrap().results[0].verdict,
            Verdict::Fail
        );
        let mut plain_grey_only =
            Analyzer::new(&[OFCOM_ANNEX_1], ViewingCondition::Default, sdr_format).unwrap();
        for frame in &grey_half {
            plain_grey_only.push(frame).unwrap();
        }
        let expected_grey = plain_grey_only.finish().unwrap();

        for post_feed in 0..6_u8 {
            let mut parallel = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1],
                ViewingCondition::Default,
                sdr_format,
                NonZeroUsize::new(4).unwrap(),
                true,
                0,
            )
            .unwrap();
            assert!(
                parallel.primary_mut().lazy_red_share.is_some(),
                "8-bit Ofcom bounds pass must enable deferred red-share"
            );
            source(&mut parallel, &grey_half);
            match post_feed {
                0 => assert_eq!(parallel.replay_stretches(None), [] as [(u64, u64); 0]),
                1 => assert!(!parallel.replay_parallel(None, 2, || (), |(), _, _, _, _, _| {})),
                2 => assert!(!parallel.release_pass1_buffers_if_ready()),
                3 => parallel.replay_recent(None, |_, _| {}),
                4 => parallel.replay_recent_arc(None, |_, _| {}),
                _ => assert!(!parallel.release_pass1_flash_buffers()),
            }
            parallel.feed(|_| {}).unwrap();
            let mut offer_err = None;
            let feed_res = parallel.feed(|offer| {
                for (i, frame) in red_flash_half.iter().enumerate() {
                    let next = red_flash_half.get(i + 1).map(Frame::timestamp);
                    if let Err(err) = offer(frame.clone(), next) {
                        offer_err = Some(err);
                        break;
                    }
                }
            });
            assert_eq!(offer_err, Some(AnalysisError::Pass1BuffersReleased));
            assert_eq!(feed_res, Err(AnalysisError::Pass1BuffersReleased));
            assert_eq!(
                parallel.finish(None).unwrap().expect("resolved"),
                expected_grey
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies end-of-feed flash release parity, pending counting state, extrema release, and captures across four thread counts"
    )]
    fn release_flash_on_feed_end_matches_single_pass_across_thread_counts() {
        let format = *pictures(true)[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        // Combine full-frame luminance flashes and moving vertical stripes right up to the last
        // frame so both flash state and in-flight pattern bounds are active at EOF.
        let frames: Vec<Frame> = (0..36_i64)
            .map(|pts| {
                let shift = usize::try_from((pts % 4) * 2).unwrap();
                let flash_hi = pts % 2 == 0;
                let rgb: Vec<u16> = (0..128 * 64)
                    .flat_map(|i| {
                        let x = i % 128;
                        let y = i / 128;
                        let v = if y < 32 {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                255
                            } else {
                                0
                            }
                        } else if flash_hi {
                            255
                        } else {
                            0
                        };
                        [v; 3]
                    })
                    .collect();
                Frame::new(format, Timestamp { pts, time_base }, Pixels::PackedRgb(rgb)).unwrap()
            })
            .collect();

        let rules = &crate::rule_set::RULE_SETS;
        let mut plain = Analyzer::new(rules, ViewingCondition::Default, format).unwrap();
        for frame in &frames {
            plain.push(frame).unwrap();
        }
        let single_pass = plain.finish().unwrap();

        for threads in [4_usize, 8, 12, 24] {
            let mut positions_without_release = None;
            for release in [false, true] {
                let mut parallel = ParallelAnalyzer::new(
                    rules,
                    ViewingCondition::Default,
                    format,
                    NonZeroUsize::new(threads).unwrap(),
                    true,
                    1 << 20,
                )
                .unwrap();
                parallel.see_scans(crate::analysis::pattern_async::ScansSeen::None);
                parallel.keep_recent(1 << 20);
                if release {
                    parallel.release_flash_on_feed_end();
                }
                let mut positions = std::collections::BTreeSet::new();
                parallel
                    .feed_with_pictures(
                        |offer| {
                            for (i, frame) in frames.iter().enumerate() {
                                let next = frames.get(i + 1).map(Frame::timestamp);
                                assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                            }
                        },
                        |pos, _| {
                            positions.insert(pos);
                        },
                    )
                    .unwrap();
                if release {
                    assert!(
                        !parallel
                            .primary_mut()
                            .countings
                            .iter()
                            .any(crate::analysis::CountingStage::is_pending_for_end),
                        "threads={threads}: release_flash_on_feed_end must flush pending counting stages"
                    );
                } else {
                    assert!(
                        parallel
                            .primary_mut()
                            .countings
                            .iter()
                            .any(crate::analysis::CountingStage::is_pending_for_end),
                        "threads={threads}: expected at least one pending counting stage at feed end"
                    );
                }
                let extrema_empty = parallel.analyzers[0]
                    .detections
                    .iter()
                    .all(|d| d.extrema.is_empty());
                assert_eq!(
                    extrema_empty, release,
                    "threads={threads} release={release}: detection extrema release mismatch"
                );
                parallel.replay_recent(None, |pos, _| {
                    positions.insert(pos);
                });
                assert!(
                    !positions.is_empty(),
                    "threads={threads} release={release}: expected captured failure positions"
                );
                for (first, last) in parallel.replay_stretches(None) {
                    for pos in first..=last {
                        parallel.replay(pos, &frames[usize::try_from(pos).unwrap()]);
                    }
                }
                let analysis = parallel.finish(None).unwrap().expect("resolved");
                assert_eq!(
                    analysis, single_pass,
                    "threads={threads} release={release} must match single-pass analysis"
                );
                if let Some(ref expected_pos) = positions_without_release {
                    assert_eq!(
                        &positions, expected_pos,
                        "threads={threads}: release_flash_on_feed_end changed captured positions"
                    );
                } else {
                    positions_without_release = Some(positions);
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies early Pass-1 flash flush parity on last-frame luminance and red failures with a timestamp gap across rule sets, thread counts, replay modes, and stated end times"
    )]
    fn early_flash_flush_matches_single_pass_with_last_frame_failures_and_gap() {
        use crate::analysis::Verdict;
        use crate::rule_set::{FlashKind, RULE_SETS, TRACE_2024};

        let format = *pictures(true)[0].format();
        let time_base = TimeBase::new(1, 24).unwrap();
        // Rapid alternating luminance and saturated-red flashes around a timestamp gap right
        // before the end, ending on the very last frame.
        let timestamps: [i64; 32] = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 48, 49, 50, 51, 52, 53,
            54, 55, 56, 57, 62, 63, 64, 65,
        ];
        let build_frames = |with_stripes: bool| -> Vec<Frame> {
            timestamps
                .iter()
                .enumerate()
                .map(|(idx, &pts)| {
                    let shift = (idx % 4) * 2;
                    let flash_hi = idx.is_multiple_of(2);
                    let rgb: Vec<u16> = (0..128 * 64)
                        .flat_map(|i| {
                            let x = i % 128;
                            let y = i / 128;
                            if with_stripes && y < 24 {
                                let v = if ((x + shift) / 4).is_multiple_of(2) {
                                    255
                                } else {
                                    0
                                };
                                [v, v, v]
                            } else if y < 44 {
                                let v = if flash_hi { 255 } else { 0 };
                                [v, v, v]
                            } else if flash_hi {
                                [255, 0, 0]
                            } else {
                                [0, 0, 0]
                            }
                        })
                        .collect();
                    Frame::new(format, Timestamp { pts, time_base }, Pixels::PackedRgb(rgb))
                        .unwrap()
                })
                .collect()
        };

        let plain_frames = build_frames(false);
        let striped_frames = build_frames(true);
        let last_frame = u64::try_from(timestamps.len() - 1).unwrap();
        let last_pts = timestamps[timestamps.len() - 1];
        let stated_end = Timestamp {
            pts: last_pts + 10,
            time_base,
        };

        let selections: &[(&str, &[RuleSet])] = &[
            ("trace", &[TRACE_2024]),
            ("trace+ofcom", &[TRACE_2024, OFCOM_ANNEX_1]),
            ("wcag", &[WCAG_2_3_1]),
            ("ofcom", &[OFCOM_ANNEX_1]),
            ("all6", &RULE_SETS),
        ];

        for (label, rules) in selections {
            for (with_stripes, frames) in [(false, &plain_frames), (true, &striped_frames)] {
                for stated in [None, Some(stated_end)] {
                    let mut single =
                        Analyzer::new(rules, ViewingCondition::Default, format).unwrap();
                    for frame in frames {
                        single.push(frame).unwrap();
                    }
                    let expected = match stated {
                        Some(end) => single.finish_at(end).unwrap(),
                        None => single.finish().unwrap(),
                    };

                    if *label == "all6" && stated.is_none() {
                        assert!(
                            expected.results.iter().all(|r| r.verdict == Verdict::Fail),
                            "with_stripes={with_stripes}: expected all six rule sets to fail"
                        );
                        assert!(
                            expected.results.iter().any(|r| {
                                r.failures.iter().any(|f| {
                                    f.kind == FlashKind::Luminance && f.end.frame == last_frame
                                })
                            }),
                            "with_stripes={with_stripes}: expected luminance failure ending on last frame"
                        );
                        assert!(
                            expected.results.iter().any(|r| {
                                r.failures
                                    .iter()
                                    .any(|f| f.kind == FlashKind::Red && f.end.frame == last_frame)
                            }),
                            "with_stripes={with_stripes}: expected red failure ending on last frame"
                        );
                    }

                    for (threads, use_bounds) in [
                        (1_usize, false),
                        (1, true),
                        (4, false),
                        (4, true),
                        (24, true),
                    ] {
                        let mut parallel = ParallelAnalyzer::new(
                            rules,
                            ViewingCondition::Default,
                            format,
                            NonZeroUsize::new(threads).unwrap(),
                            use_bounds,
                            0,
                        )
                        .unwrap();
                        parallel.release_flash_on_feed_end();
                        parallel
                            .feed(|offer| {
                                for (i, frame) in frames.iter().enumerate() {
                                    let next = frames.get(i + 1).map(Frame::timestamp);
                                    assert_eq!(
                                        offer(frame.clone(), next).unwrap(),
                                        Offered::Analysed
                                    );
                                }
                            })
                            .unwrap();
                        if parallel.uses_bounds_pass() {
                            assert!(
                                !parallel
                                    .primary_mut()
                                    .countings
                                    .iter()
                                    .any(crate::analysis::CountingStage::is_pending_for_end),
                                "{label} stripes={with_stripes} threads={threads}: pending stage left after feed end"
                            );
                        } else if use_bounds {
                            parallel.primary_mut().release_pass1_flash_only();
                            assert!(
                                !parallel
                                    .primary_mut()
                                    .countings
                                    .iter()
                                    .any(crate::analysis::CountingStage::is_pending_for_end),
                                "{label} stripes={with_stripes} threads={threads}: pending stage left after release_pass1_flash_only"
                            );
                        }
                        if with_stripes && parallel.uses_bounds_pass() {
                            parallel.allow_retry();
                            let handled = parallel.replay_parallel(
                                stated,
                                2,
                                || (),
                                |(), first, last, _ts, need, emit| {
                                    for pos in first..=last {
                                        if need(pos) {
                                            let f = frames[usize::try_from(pos).unwrap()].clone();
                                            if !emit(pos, Some(f)) {
                                                break;
                                            }
                                        } else if !emit(pos, None) {
                                            break;
                                        }
                                    }
                                },
                            );
                            if !handled {
                                for (first, last) in parallel.replay_stretches(stated) {
                                    for pos in first..=last {
                                        parallel
                                            .replay(pos, &frames[usize::try_from(pos).unwrap()]);
                                    }
                                }
                            }
                        } else if parallel.uses_bounds_pass() {
                            let _ = parallel.release_pass1_buffers_if_ready();
                            for (first, last) in parallel.replay_stretches(stated) {
                                for pos in first..=last {
                                    parallel.replay(pos, &frames[usize::try_from(pos).unwrap()]);
                                }
                            }
                        }
                        let actual = parallel.finish(stated).unwrap().expect("resolved");
                        assert_eq!(
                            actual, expected,
                            "{label} stripes={with_stripes} stated={stated:?} threads={threads} bounds={use_bounds}: mismatch vs single pass"
                        );
                    }
                }
            }
        }
    }
}
