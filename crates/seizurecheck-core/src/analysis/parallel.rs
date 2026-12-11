//! Independent rule sets consume the same ordered frames. A pattern worker either certifies
//! every measured frame or asks the caller for a full replay using the detailed detector.
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

use super::{Analysis, AnalysisError, Analyzer, MeasurementPass, Offered};
use crate::frame::{Frame, FrameFormat, PlanePool, Timestamp};
use crate::rule_set::{RuleSet, RuleSetId};
use crate::time_range::{Margins, TimeRange};
use crate::viewing_condition::ViewingCondition;

const QUEUE: usize = 16;
const RECENT: usize = 32;
type FrameJob = (Arc<Frame>, Option<Timestamp>);

/// Measures whole rule sets, retaining the rule selection's order and its frame history.
pub struct ParallelAnalyzer {
    analyzers: Vec<Analyzer>,
    order: Vec<RuleSetId>,
    captures: BTreeMap<u64, Arc<Frame>>,
    captures_per_worker: usize,
    plane_pool: Option<PlanePool>,
}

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
                entry.insert(Arc::clone(frame));
            }
        }
    }

    fn drain_recent(&mut self, pool: Option<&PlanePool>) {
        for evicted in self.recent.drain(..) {
            recycle_frame(evicted, pool);
        }
    }
}

impl ParallelAnalyzer {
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
            && groups.len() > 1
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
            let pattern_workers = if count >= 16 {
                (count / 4).max(2)
            } else if count >= 8 {
                2
            } else {
                1
            };
            let mut analyzer = Analyzer::new(rules, viewing, format)?.with_threads(threads)?;
            analyzer.measure_part(MeasurementPass::FlashAndBounds);
            analyzer.enable_async_pattern_bounds(pattern_workers);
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
        })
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
    #[expect(
        clippy::too_many_lines,
        reason = "the source loop and the image workers run in one thread scope and share its channels and the stop flag"
    )]
    pub fn feed<T>(
        &mut self,
        source: impl FnOnce(
            &mut dyn FnMut(Frame, Option<Timestamp>) -> Result<Offered, AnalysisError>,
        ) -> T,
    ) -> Result<T, AnalysisError> {
        let image_workers = self.analyzers.len();
        let limit = self
            .captures_per_worker
            .saturating_sub(self.captures.len().div_ceil(image_workers));
        let (first, others) = self
            .analyzers
            .split_first_mut()
            .ok_or(AnalysisError::NoFrames)?;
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
                            for (frame, next) in frames {
                                first.offer(&frame, next)?;
                                if !first.pattern_bounds_resolved() {
                                    recycle_frame(frame, worker_pool.as_ref());
                                    incomplete.store(true, Ordering::Relaxed);
                                    break;
                                }
                                captures.observe(frame, first, limit, worker_pool.as_ref());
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
                let result = source(&mut |frame, next| {
                    if incomplete.load(Ordering::Relaxed) {
                        if let Some(pool) = plane_pool {
                            pool.put_frame(frame);
                        }
                        return Ok(Offered::Ended);
                    }
                    if sender.send((Arc::new(frame), next)).is_err() {
                        return Ok(Offered::Ended);
                    }
                    Ok(Offered::Analysed)
                });
                drop(sender);
                self.captures.extend(
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?,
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
                                captures.observe(frame, analyzer, limit, None);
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
                    captures.observe(frame, first, limit, None);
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
        self.analyzers
            .iter_mut()
            .flat_map(|analyzer| analyzer.replay_stretches(end))
            .map(|(first, last)| (u64::from(first - 1), u64::from(last - 1)))
            .collect()
    }

    /// Takes the frame at `position` again. Every frame of [`Self::replay_stretches`] comes
    /// once, in order; a frame missing or not the one offered before leaves the bounds
    /// inconclusive.
    pub fn replay(&mut self, position: u64, frame: &Frame) {
        let Some(number) = position.checked_add(1).and_then(|n| u32::try_from(n).ok()) else {
            return;
        };
        for analyzer in &mut self.analyzers {
            analyzer.replay(number, frame);
        }
    }

    /// Returns all results in the requested order. An inconclusive bound that no replay
    /// settled returns `None` and the source must be read again with the detailed detector.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::finish`] and [`Analyzer::finish_at`].
    pub fn finish(mut self, end: Option<Timestamp>) -> Result<Option<Analysis>, AnalysisError> {
        if !self.analyzers.iter_mut().all(Analyzer::settle_replay) {
            return Ok(None);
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
        for threads in [4, 12] {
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
    fn a_held_stripe_panel_requires_the_detailed_history() {
        let frames = pictures(true);
        let mut direct =
            Analyzer::new(&RULES, ViewingCondition::Default, *frames[0].format()).unwrap();
        for frame in &frames {
            direct.push(frame).unwrap();
        }
        let expected = direct.finish().unwrap();
        for threads in [4, 12] {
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
        for threads in [4, 12] {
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
