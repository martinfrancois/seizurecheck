//! Independent rule sets consume the same ordered frames. A pattern worker either certifies
//! every measured frame or asks the caller for a full replay using the detailed detector.
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

use super::replay::WindowEnd;
use super::{Analysis, AnalysisError, Analyzer, MeasurementPass, Offered};
use crate::frame::{Frame, FrameFormat, Pixels, PlanePool, Timestamp};
use crate::rule_set::{RuleSet, RuleSetId};
use crate::time_range::{Margins, TimeRange};
use crate::viewing_condition::ViewingCondition;

const QUEUE: usize = 32;
const RECENT: usize = 32;
type FrameJob = (Arc<Frame>, Option<Timestamp>);

/// Measures whole rule sets, retaining the rule selection's order and its frame history.
pub struct ParallelAnalyzer {
    analyzers: Vec<Analyzer>,
    order: Vec<RuleSetId>,
    captures: BTreeMap<u64, Arc<Frame>>,
    captures_per_worker: usize,
    plane_pool: Option<PlanePool>,
    window: ReplayWindow,
    /// Only the caller supplies frames from outside the retained window.
    /// A per-analysis key lets us check every sample without storing another copy.
    replay_key: RandomState,
    fingerprints: Vec<u64>,
}

type PictureSink<'a> = dyn FnMut(u64, &Frame) + Send + 'a;

#[derive(Default)]
struct Captures {
    recent: VecDeque<Arc<Frame>>,
    saved: BTreeMap<u64, Arc<Frame>>,
}

fn recycle_frame(frame: Arc<Frame>, pool: Option<&PlanePool>) {
    if let Some(pool) = pool
        && let Ok(owned) = Arc::try_unwrap(frame)
    {
        pool.put_frame(owned);
    }
}

impl Captures {
    fn observe(
        &mut self,
        frame: Arc<Frame>,
        analyzer: &Analyzer,
        limit: usize,
        pool: Option<&PlanePool>,
        sink: &mut Option<&mut PictureSink<'_>>,
    ) {
        if self.saved.len() >= limit {
            recycle_frame(frame, pool);
            return;
        }
        self.recent.push_back(frame);
        if self.recent.len() > RECENT
            && let Some(evicted) = self.recent.pop_front()
        {
            recycle_frame(evicted, pool);
        }
        for start in analyzer.flash_starts() {
            if self.saved.len() >= limit {
                break;
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = self.saved.entry(start.frame)
                && let Some(frame) = self
                    .recent
                    .iter()
                    .rev()
                    .find(|frame| frame.timestamp() == start.timestamp)
            {
                if let Some(sink) = sink {
                    sink(start.frame, frame);
                } else {
                    entry.insert(Arc::clone(frame));
                }
            }
        }
    }

    fn drain_recent(&mut self, pool: Option<&PlanePool>) {
        for evicted in self.recent.drain(..) {
            recycle_frame(evicted, pool);
        }
    }
}

#[derive(Default)]
struct ReplayWindow {
    pictures: VecDeque<Arc<Frame>>,
    used: usize,
    budget: usize,
    handed_off: bool,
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

    fn save(&mut self, frame: &Arc<Frame>, pool: Option<&PlanePool>) {
        self.used += Self::size(frame);
        self.pictures.push_back(Arc::clone(frame));
        self.trim(pool);
    }

    fn trim(&mut self, pool: Option<&PlanePool>) {
        while self.used > self.budget || self.pictures.len() > 512 {
            if let Some(old) = self.pictures.pop_front() {
                self.used -= Self::size(&old);
                recycle_frame(old, pool);
            }
        }
    }
}

impl ParallelAnalyzer {
    #[cfg(test)]
    pub(super) fn primary_mut(&mut self) -> &mut Analyzer {
        &mut self.analyzers[0]
    }

    /// Reuse decoded frames while they fit in the supplied byte budget.
    /// Once external replay starts, changes to this budget have no effect.
    pub fn keep_recent(&mut self, bytes: usize) {
        if !self.window.handed_off
            && self.analyzers.len() == 1
            && self.analyzers[0].ledger.is_some()
        {
            self.window.budget = bytes;
            self.window.trim(self.plane_pool.as_ref());
            if bytes == 0 {
                self.analyzers[0].release_window();
            }
        }
    }

    /// Finish all pattern stretches still in memory before opening the file again.
    pub fn replay_recent(&mut self, end: Option<Timestamp>, mut picture: impl FnMut(u64, &Frame)) {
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

    /// Gives the ordinary analyzer a dedicated pool, or divides the threads among compatible
    /// sets of rules when `parallel` is enabled. `image_bytes` limits how many source frames
    /// are retained for reports. Each flash worker also keeps up to 32 recent input pictures while a failure can still be dated to them.
    ///
    /// # Errors
    ///
    /// An invalid rule set, frame format or viewing condition, or a worker that fails to start.
    pub fn new(
        rules: &[RuleSet],
        viewing: ViewingCondition,
        format: FrameFormat,
        threads: NonZeroUsize,
        parallel: bool,
        image_bytes: u64,
    ) -> Result<Self, AnalysisError> {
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
        let separate = parallel
            && (groups.len() > 1 || rules.iter().any(|rule| rule.pattern.is_some()))
            && count >= 4
            && unique
            && format.field_order == crate::frame::FieldOrder::Progressive
            && matches!(
                format.colour.transfer,
                crate::colour::Transfer::SdrVideo | crate::colour::Transfer::Srgb
            );
        if separate {
            // Share one photometry, detection and thread pool across all rule sets and
            // run pattern bounds asynchronously as dynamic single-threaded tasks on the
            // same pool so unused pattern capacity returns to flash bands automatically.
            // Dense frames keep the spatial scans busy long enough to stall
            // the ordered reader. Leave half the pool for flash detection and
            // cap the number of full-frame scratch buffers on larger machines.
            let pattern_workers = if count >= 16 {
                (count / 2).min(12)
            } else if count >= 8 {
                2
            } else {
                1
            };
            let mut analyzer = Analyzer::new(rules, viewing, format)?.with_threads(threads)?;
            analyzer.measure_part(MeasurementPass::FlashAndBounds);
            // Stay within the two worker allowances reserved per rule by the CLI.
            analyzer.enable_async_pattern_bounds(pattern_workers.min(rules.len() * 2));
            analyzer.enable_pattern_replay(rules, viewing);
            let bytes = 6u64
                .saturating_mul(u64::from(format.width))
                .saturating_mul(u64::from(format.height));
            let captures_per_worker = image_bytes.checked_div(bytes).map_or(0, |captures| {
                usize::try_from(captures).unwrap_or(usize::MAX)
            });
            return Ok(Self {
                analyzers: vec![analyzer],
                order: rules.iter().map(|rule| rule.id).collect(),
                captures: BTreeMap::new(),
                captures_per_worker,
                plane_pool: None,
                window: ReplayWindow::default(),
                replay_key: RandomState::new(),
                fingerprints: Vec::new(),
            });
        }
        let mut analyzer = Analyzer::new(rules, viewing, format)?.with_threads(threads)?;
        analyzer.measure_part(MeasurementPass::Both);
        Ok(Self {
            analyzers: vec![analyzer],
            order: rules.iter().map(|rule| rule.id).collect(),
            captures: BTreeMap::new(),
            captures_per_worker: 0,
            plane_pool: None,
            window: ReplayWindow::default(),
            replay_key: RandomState::new(),
            fingerprints: Vec::new(),
        })
    }

    /// Raises or adjusts the asynchronous pattern pre-scan concurrency limit when the
    /// caller has verified memory headroom for additional worker scratch buffers.
    /// Must be called before feeding any frames; calls after the first frame are ignored.
    pub fn set_pattern_workers(&mut self, workers: usize) {
        if self.analyzers.len() == 1
            && self.analyzers[0].frames == 0
            && self.analyzers[0].pass.uses_bounds()
        {
            self.analyzers[0].enable_async_pattern_bounds(workers);
        }
    }

    /// Attaches a plane pool so decoded sample buffers are returned to the decoder once consumed.
    pub fn set_plane_pool(&mut self, pool: PlanePool) {
        self.plane_pool = Some(pool);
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

    /// Limits all groups to the same range and margins. A group using the whole-picture
    /// area bound requires a replay with the detailed detector when a range is requested.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::limit_to`].
    pub fn limit_to(&mut self, range: TimeRange, margins: Margins) -> Result<(), AnalysisError> {
        for analyzer in &mut self.analyzers {
            analyzer.limit_to(range, margins)?;
        }
        // The time range can truncate the last picture before its physical successor.
        // The presence bound uses whole picture durations.
        for analyzer in &mut self.analyzers {
            if analyzer.pass.uses_bounds() {
                analyzer.unresolved = true;
                analyzer.ledger = None;
            }
        }
        Ok(())
    }

    /// Offers each frame to every group. Once a bound needs detailed history the callback
    /// receives [`Offered::Ended`] on the next offer, and [`Self::resolved`] is false.
    ///
    /// # Errors
    ///
    /// A worker that fails to start, or the errors of [`Analyzer::offer`].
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
        let image_workers = self.analyzers.len();
        let limit = self
            .captures_per_worker
            .saturating_sub(self.captures.len().div_ceil(image_workers));
        let (first, others) = self
            .analyzers
            .split_first_mut()
            .ok_or(AnalysisError::NoFrames)?;
        let window = &mut self.window;
        let plane_pool = self.plane_pool.as_ref();
        if others.is_empty() && !first.pass.uses_bounds() {
            return Ok(source(&mut |frame, next| {
                let offered = first.offer(&frame, next)?;
                if let Some(pool) = plane_pool {
                    pool.put_frame(frame);
                }
                Ok(offered)
            }));
        }
        let incomplete = AtomicBool::new(false);
        thread::scope(|scope| {
            if others.is_empty() && first.pass.uses_bounds() {
                let (sender, frames) = mpsc::sync_channel::<FrameJob>(QUEUE);
                let incomplete = &incomplete;
                let worker_pool = plane_pool.cloned();
                let worker = thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let bands = Arc::clone(&first.bands);
                        bands.install(move || {
                            let mut captures = Captures::default();
                            let mut batch: Vec<FrameJob> =
                                Vec::with_capacity(super::batch::MAX_BATCH_FRAMES);
                            loop {
                                batch.clear();
                                let Ok(first_job) = frames.recv() else {
                                    break;
                                };
                                batch.push(first_job);
                                if first.frames >= 3 {
                                    while batch.len() < super::batch::MAX_BATCH_FRAMES {
                                        match frames.recv() {
                                            Ok(job) => batch.push(job),
                                            Err(_) => break,
                                        }
                                    }
                                }
                                let mut stop = false;
                                first.offer_batch(&batch, &mut |idx, analyzer| {
                                    let frame = Arc::clone(&batch[idx].0);
                                    if !analyzer.pattern_bounds_resolved() {
                                        recycle_frame(frame, worker_pool.as_ref());
                                        incomplete.store(true, Ordering::Relaxed);
                                        stop = true;
                                        return;
                                    }
                                    if window.budget > 0 {
                                        window.save(&frame, worker_pool.as_ref());
                                        if analyzer.frames % 32 == 0 {
                                            analyzer.use_window(
                                                &window.pictures,
                                                WindowEnd::Reading,
                                                sink.as_deref_mut().unwrap_or(&mut |_, _| {}),
                                            );
                                        }
                                    }
                                    captures.observe(
                                        frame,
                                        analyzer,
                                        limit,
                                        worker_pool.as_ref(),
                                        &mut sink,
                                    );
                                })?;
                                // Release the batch's own Arc references once all frames were observed.
                                for (frame, _) in batch.drain(..) {
                                    recycle_frame(frame, worker_pool.as_ref());
                                }
                                if stop {
                                    break;
                                }
                            }
                            first.flush_async_pattern_bounds();
                            captures.drain_recent(worker_pool.as_ref());
                            if !first.pattern_bounds_resolved() {
                                incomplete.store(true, Ordering::Relaxed);
                            }
                            Ok::<_, AnalysisError>(captures.saved)
                        })
                    })
                    .map_err(|_| AnalysisError::ThreadsNotStarted)?;
                let (fp_tx, fp_rx) = mpsc::sync_channel::<Arc<Frame>>(QUEUE);
                let fp_key = &self.replay_key;
                let fp_pool = plane_pool.cloned();
                let fp_worker = thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let mut fps = Vec::new();
                        for frame in fp_rx {
                            fps.push(fp_key.hash_one(frame.pixels()));
                            recycle_frame(frame, fp_pool.as_ref());
                        }
                        fps
                    })
                    .map_err(|_| AnalysisError::ThreadsNotStarted)?;
                let result = source(&mut |frame, next| {
                    if incomplete.load(Ordering::Relaxed) {
                        if let Some(pool) = plane_pool {
                            pool.put_frame(frame);
                        }
                        return Ok(Offered::Ended);
                    }
                    let frame = Arc::new(frame);
                    let fp_frame = Arc::clone(&frame);
                    if sender.send((frame, next)).is_err() {
                        recycle_frame(fp_frame, plane_pool);
                        return Ok(Offered::Ended);
                    }
                    if fp_tx.send(fp_frame).is_err() {
                        return Ok(Offered::Ended);
                    }
                    Ok(Offered::Analysed)
                });
                drop(sender);
                drop(fp_tx);
                self.captures.extend(
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?,
                );
                self.fingerprints.extend(
                    fp_worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                );
                return Ok(result);
            }
            let mut senders = Vec::new();
            let mut workers = Vec::new();
            for analyzer in others {
                let (sender, frames) = mpsc::sync_channel::<FrameJob>(QUEUE);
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
                                captures.observe(frame, analyzer, limit, None, &mut None);
                            }
                            Ok::<_, AnalysisError>(captures.saved)
                        })
                        .map_err(|_| AnalysisError::ThreadsNotStarted)?,
                );
            }
            let mut captures = Captures::default();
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
                if first.pattern_bounds_resolved() {
                    captures.observe(frame, first, limit, None, &mut None);
                } else {
                    // This frame was analysed. Stop the next offer so a first-frame
                    // replay still tells the decoder it read a picture.
                    incomplete.store(true, Ordering::Relaxed);
                }
                Ok(offered)
            });
            drop(senders);
            self.captures.extend(captures.saved);
            for worker in workers {
                self.captures.extend(
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?,
                );
            }
            Ok(result)
        })
    }

    /// The stretches of frames, by position from 0 and inclusive, in order, whose patterns
    /// the analysis measures again in detail through [`Self::replay`] once every frame was
    /// offered. `end` is the end of the last frame, as for [`Self::finish`].
    pub fn replay_stretches(&mut self, end: Option<Timestamp>) -> Vec<(u64, u64)> {
        self.window = ReplayWindow {
            handed_off: true,
            ..ReplayWindow::default()
        };
        self.analyzers
            .iter_mut()
            .flat_map(|analyzer| analyzer.replay_stretches(end))
            .map(|(first, last)| (u64::from(first - 1), u64::from(last - 1)))
            .collect()
    }

    /// Replays all independent pattern stretches concurrently across `workers` threads when
    /// multiple stretches remain after Pass 1. Returns `true` if parallel replay handled all
    /// stretches (including per-stretch trial retries), or `false` if the caller should run
    /// the sequential [`Self::replay_stretches`] / [`Self::replay`] path instead.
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
        if self.analyzers.len() != 1 || workers <= 1 {
            return false;
        }
        if self.analyzers[0].pending_replay_stretch_count() <= 1 {
            return false;
        }
        self.window = ReplayWindow {
            handed_off: true,
            ..ReplayWindow::default()
        };
        let fingerprints = &self.fingerprints;
        let replay_key = &self.replay_key;
        let verify = |position: u64, frame: &Frame| {
            let expected = usize::try_from(position)
                .ok()
                .and_then(|i| fingerprints.get(i));
            expected == Some(&replay_key.hash_one(frame.pixels()))
        };
        self.analyzers[0].replay_stretches_parallel(
            end,
            workers,
            &make_reader,
            &read_stretch,
            &verify,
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

    /// The replay figures of every analyzer, for the tests that compare a replay with an
    /// uninterrupted pass.
    #[cfg(test)]
    fn replay_counts(&self) -> super::replay::ReplayCounts {
        self.analyzers.iter().fold(
            super::replay::ReplayCounts::default(),
            |mut sum, analyzer| {
                sum.merge(analyzer.replay_counts());
                sum
            },
        )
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
            number.filter(|_| expected == Some(&self.replay_key.hash_one(frame.pixels())))
        else {
            for analyzer in &mut self.analyzers {
                analyzer.unresolved = true;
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
    use super::*;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{BitDepth, FieldOrder, Pixels, TimeBase};
    use crate::rule_set::{ITU_R_BT1702_3, OFCOM_ANNEX_1, WCAG_2_3_1};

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
    fn replay_counts_on_stripes_plateaus_gaps_and_reversals_match_a_direct_pass() {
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
            let stretches = parallel.replay_stretches(None);
            let stretches_count = u64::try_from(stretches.len()).unwrap();
            let replayed: u64 = stretches.iter().map(|(first, last)| last - first + 1).sum();
            for (first, last) in stretches {
                for position in first..=last {
                    parallel.replay(position, &frames[usize::try_from(position).unwrap()]);
                }
            }
            let counts = parallel.replay_counts();
            assert_eq!(counts.stretches, stretches_count, "{footage:?}");
            assert_eq!(counts.replayed, replayed, "{footage:?}");
            if matches!(footage, Footage::Persistent) {
                assert!(counts.inconclusive > 0, "{footage:?}");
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
    fn a_budget_change_preserves_external_replay() {
        let frames = pictures(true);
        let mut analysis = grouped(&frames, 4);
        let stretches = analysis.replay_stretches(None);
        assert_ne!(stretches, Vec::new());
        for (first, last) in stretches {
            for position in first..=last {
                analysis.replay(position, &frames[usize::try_from(position).unwrap()]);
                if position == first {
                    analysis.keep_recent(0);
                }
            }
        }
        assert!(analysis.finish(None).unwrap().is_some());
    }

    #[test]
    fn shrinking_the_window_immediately_releases_pictures() {
        let frames = pictures(true);
        let mut parallel = with_window(&frames);
        source(&mut parallel, &frames);
        let bytes = ReplayWindow::size(&frames[0].clone());
        parallel.keep_recent(2 * bytes);
        assert_eq!(parallel.window.pictures.len(), 2);
        assert_eq!(parallel.window.used, 2 * bytes);
        parallel.keep_recent(0);
        assert_eq!(parallel.window.pictures.len(), 0);
        assert_eq!(parallel.window.used, 0);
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
                let mut starts = Vec::new();
                parallel.replay_recent(None, |position, _| starts.push(position));
                assert_eq!(starts, [0, 3]);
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
    fn a_time_range_requires_detailed_history_before_certifying_its_last_frame() {
        use crate::time_range::Seconds;
        use core::num::NonZeroU64;
        let format = *pictures(false)[0].format();
        let mut analysis = ParallelAnalyzer::new(
            &RULES,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(12).unwrap(),
            true,
            0,
        )
        .unwrap();
        let end = Seconds::new(45, NonZeroU64::new(100).unwrap());
        analysis
            .limit_to(
                TimeRange::new(Seconds::ZERO, Some(end)).unwrap(),
                Margins {
                    before: Seconds::ZERO,
                    after: Seconds::ZERO,
                    from_start: false,
                },
            )
            .unwrap();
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
        assert!(analysis.finish(None).unwrap().is_none());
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
}
