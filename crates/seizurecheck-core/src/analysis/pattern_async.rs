//! Frame-parallel worker pool for stateless spatial pattern-bound pre-scans.
//!
//! Pre-scan jobs execute single-threaded per frame (`Bands::new(width)`) as dynamic
//! tasks on the shared [`Bands`] pool (capped to `max_concurrent` concurrent pattern
//! tasks so flash analysis always keeps the remaining cores, while light-pattern scenes
//! automatically lend unused pattern cores back to flash bands). Completed pre-scans are
//! reordered by frame number and applied sequentially on the analyzer thread so pattern
//! state and verdicts stay bit-exact.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use super::replay::Restart;
use crate::bands::Bands;
use crate::frame::Timestamp;
use crate::pattern::{
    Band, PreScanScratch, PreScanned, pre_scan_bound_pair, pre_scan_bound_single,
};
use crate::rule_set::{AreaLimit, CriticalDifference};

/// Per-stage photometry snapshot captured on frame arrival for pattern-bound evaluation.
pub(super) struct BoundStageSnapshot {
    pub(super) photometry: usize,
    pub(super) luminance: Arc<Vec<u32>>,
    pub(super) block_ranges: Arc<Vec<(u32, u32)>>,
    pub(super) range: (u32, u32),
    pub(super) repeated: bool,
    pub(super) peer_index: Option<usize>,
}

/// Stateless spatial pre-scan plan for one detector or one fused peer pair.
pub(super) enum StagePreScanPlan {
    Single {
        stage_idx: usize,
        critical: CriticalDifference,
        band: Band,
        least_pairs: u8,
        checkerboards_exempt: bool,
    },
    Pair {
        first_idx: usize,
        second_idx: usize,
        cutoff: u32,
        crit_a: CriticalDifference,
        crit_b: CriticalDifference,
        band: Band,
        least_pairs: u8,
        checkerboards_exempt_a: bool,
        checkerboards_exempt_b: bool,
    },
}

/// One frame submitted to the pattern pre-scan worker pool.
pub(super) struct PreScanJob {
    pub(super) number: u32,
    pub(super) timestamp: Timestamp,
    pub(super) offered_end: Option<i128>,
    pub(super) snapshots: Vec<BoundStageSnapshot>,
    pub(super) plans: Vec<StagePreScanPlan>,
    pub(super) limits: Arc<[AreaLimit]>,
    pub(super) pixels: u64,
    /// What a detailed pattern pass from the next frame takes over, when one can follow.
    pub(super) restart: Option<Arc<Restart>>,
}

/// Completed frame pre-scan returned to the analyzer thread for ordered application.
pub(super) struct PreScanOut {
    pub(super) number: u32,
    pub(super) timestamp: Timestamp,
    pub(super) offered_end: Option<i128>,
    pub(super) snapshots: Vec<BoundStageSnapshot>,
    /// Per pattern stage, `Some(PreScanned)` when a spatial scan ran, `None` for
    /// stand-in, repeated, or agreeing-peer stages handled directly in order.
    pub(super) prescanned: Vec<Option<PreScanned>>,
    pub(super) cancelled: bool,
    pub(super) restart: Option<Arc<Restart>>,
}

/// Single-threaded bands and pre-scan buffers kept warm between worker tasks.
struct WorkerScratch {
    bands: Bands,
    prescan: PreScanScratch,
}

// A worker owns one scratch set from submission until it returns that set.
// The same lock protects the last pop and the return, so a new job either
// starts a worker or finds one that will still check the queue.
struct Work {
    jobs: VecDeque<PreScanJob>,
    idle: Vec<WorkerScratch>,
}

struct SharedState {
    width: usize,
    max_concurrent: usize,
    work: Mutex<Work>,
    cancel: AtomicBool,
    detailed: AtomicBool,
    tx: mpsc::Sender<PreScanOut>,
}

impl SharedState {
    fn enqueue(&self, job: PreScanJob) -> Option<WorkerScratch> {
        let mut work = self
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work.jobs.push_back(job);
        work.idle.pop()
    }
}

/// Dynamic frame-parallel task scheduler + ordered sequencer for pattern bounds on shared [`Bands`].
pub(super) struct AsyncPatternBounds {
    bands: Arc<Bands>,
    shared: Arc<SharedState>,
    rx: mpsc::Receiver<PreScanOut>,
    max_in_flight: usize,
    in_flight: usize,
    next_apply: u32,
    pending: BTreeMap<u32, PreScanOut>,
}

impl core::fmt::Debug for AsyncPatternBounds {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AsyncPatternBounds")
            .field("max_concurrent", &self.shared.max_concurrent)
            .field("in_flight", &self.in_flight)
            .field("next_apply", &self.next_apply)
            .finish_non_exhaustive()
    }
}

impl AsyncPatternBounds {
    /// Schedules up to `max_concurrent` single-threaded frame pre-scan tasks on `bands`.
    pub(super) fn new(max_concurrent: usize, width: usize, bands: Arc<Bands>) -> Self {
        let max_concurrent = max_concurrent.max(1);
        let max_in_flight = (max_concurrent * 3).max(16);
        let (done_tx, done_rx) = mpsc::channel::<PreScanOut>();
        Self {
            bands,
            shared: Arc::new(SharedState {
                width,
                max_concurrent,
                work: Mutex::new(Work {
                    jobs: VecDeque::with_capacity(max_in_flight),
                    idle: (0..max_concurrent)
                        .map(|_| WorkerScratch {
                            bands: Bands::new(width),
                            prescan: PreScanScratch::default(),
                        })
                        .collect(),
                }),
                cancel: AtomicBool::new(false),
                detailed: AtomicBool::new(false),
                tx: done_tx,
            }),
            rx: done_rx,
            max_in_flight,
            in_flight: 0,
            next_apply: 1,
            pending: BTreeMap::new(),
        }
    }

    /// Whether the number of in-flight frames has reached the backpressure cap.
    pub(super) fn is_full(&self) -> bool {
        self.in_flight >= self.max_in_flight
    }

    pub(super) fn detailed(&self, active: bool) {
        self.shared.detailed.store(active, Ordering::Relaxed);
    }

    /// Signals workers to drop remaining queued jobs immediately after a frame becomes unresolved.
    pub(super) fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    /// Submits one frame's spatial pre-scan job. Frames with no spatial plans bypass workers.
    pub(super) fn submit(&mut self, job: PreScanJob) {
        self.in_flight += 1;
        if job.plans.is_empty() || self.shared.cancel.load(Ordering::Relaxed) {
            let cancelled = self.shared.cancel.load(Ordering::Relaxed);
            let prescanned = (0..job.snapshots.len()).map(|_| None).collect();
            self.pending.insert(
                job.number,
                PreScanOut {
                    number: job.number,
                    timestamp: job.timestamp,
                    offered_end: job.offered_end,
                    snapshots: job.snapshots,
                    prescanned,
                    cancelled,
                    restart: job.restart,
                },
            );
            return;
        }
        if let Some(scratch) = self.shared.enqueue(job) {
            let shared = Arc::clone(&self.shared);
            self.bands.spawn(move || drain_worker(&shared, scratch));
        }
    }

    /// Non-blockingly drains completed worker results and pops the next in-order frame if ready.
    pub(super) fn try_take_ready(&mut self) -> Option<PreScanOut> {
        while let Ok(done) = self.rx.try_recv() {
            self.pending.insert(done.number, done);
        }
        if let Some(ready) = self.pending.remove(&self.next_apply) {
            self.next_apply += 1;
            self.in_flight -= 1;
            return Some(ready);
        }
        None
    }

    /// Blocks until the next in-order frame completes, or returns `None` when none remain.
    pub(super) fn take_next_blocking(&mut self) -> Option<PreScanOut> {
        if self.in_flight == 0 {
            return None;
        }
        loop {
            if let Some(ready) = self.pending.remove(&self.next_apply) {
                self.next_apply += 1;
                self.in_flight -= 1;
                return Some(ready);
            }
            let Ok(done) = self.rx.recv() else {
                self.in_flight = 0;
                return None;
            };
            self.pending.insert(done.number, done);
        }
    }
}

impl Drop for AsyncPatternBounds {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }
}

fn drain_worker(shared: &SharedState, mut scratch: WorkerScratch) {
    loop {
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(job) = work.jobs.pop_front() else {
            work.idle.push(scratch);
            return;
        };
        drop(work);
        pre_scan_job(shared, job, &mut scratch);
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the single and paired scans share one scratch area and send one result"
)]
fn pre_scan_job(shared: &SharedState, job: PreScanJob, scratch: &mut WorkerScratch) {
    let width = shared.width;
    let WorkerScratch {
        bands: local_bands,
        prescan: scratch,
    } = scratch;
    let stage_count = job.snapshots.len();
    let mut prescanned: Vec<Option<PreScanned>> = (0..stage_count).map(|_| None).collect();
    if shared.cancel.load(Ordering::Relaxed) {
        let _ = shared.tx.send(PreScanOut {
            number: job.number,
            timestamp: job.timestamp,
            offered_end: job.offered_end,
            snapshots: job.snapshots,
            prescanned,
            cancelled: true,
            restart: job.restart,
        });
        return;
    }
    let limits = &job.limits;
    let pixels = job.pixels;
    let exceeds = |count| limits.iter().any(|area| area.is_exceeded(count, pixels));
    let shortcut = job.restart.is_some()
        && shared.detailed.load(Ordering::Relaxed)
        && job.snapshots.iter().all(|s| !s.repeated);
    let large = |result: &PreScanned| {
        matches!(
            result,
            PreScanned::OverMapped { .. } | PreScanned::LargePresence { .. }
        )
    };
    for plan in job.plans {
        match plan {
            StagePreScanPlan::Single {
                stage_idx,
                critical,
                band,
                least_pairs,
                checkerboards_exempt,
            } => {
                let snap = &job.snapshots[stage_idx];
                let res = pre_scan_bound_single(
                    &snap.luminance,
                    width,
                    critical,
                    &band,
                    least_pairs,
                    checkerboards_exempt,
                    &snap.block_ranges,
                    snap.range,
                    local_bands,
                    scratch,
                    &exceeds,
                );
                if shortcut && large(&res) {
                    for item in &mut prescanned {
                        let known = item.as_ref().and_then(PreScanned::known_mapped);
                        *item = Some(PreScanned::Unresolved(known));
                    }
                    prescanned[stage_idx] = Some(PreScanned::Unresolved(res.known_mapped()));
                    break;
                }
                let unresolved = matches!(res, PreScanned::Unresolved(_));
                prescanned[stage_idx] = Some(res);
                if unresolved {
                    break;
                }
            }
            StagePreScanPlan::Pair {
                first_idx,
                second_idx,
                cutoff,
                crit_a,
                crit_b,
                band,
                least_pairs,
                checkerboards_exempt_a,
                checkerboards_exempt_b,
            } => {
                let snap = &job.snapshots[first_idx];
                let (res_a, res_b) = pre_scan_bound_pair(
                    &snap.luminance,
                    width,
                    crit_a,
                    crit_b,
                    cutoff,
                    &band,
                    least_pairs,
                    checkerboards_exempt_a,
                    checkerboards_exempt_b,
                    &snap.block_ranges,
                    snap.range,
                    local_bands,
                    scratch,
                    &exceeds,
                );
                if shortcut && (large(&res_a) || large(&res_b)) {
                    for item in &mut prescanned {
                        let known = item.as_ref().and_then(PreScanned::known_mapped);
                        *item = Some(PreScanned::Unresolved(known));
                    }
                    prescanned[first_idx] = Some(PreScanned::Unresolved(res_a.known_mapped()));
                    prescanned[second_idx] = Some(PreScanned::Unresolved(res_b.known_mapped()));
                    break;
                }
                let unresolved = matches!(res_a, PreScanned::Unresolved(_))
                    || matches!(res_b, PreScanned::Unresolved(_));
                prescanned[first_idx] = Some(res_a);
                prescanned[second_idx] = Some(res_b);
                if unresolved {
                    break;
                }
            }
        }
    }
    let _ = shared.tx.send(PreScanOut {
        number: job.number,
        timestamp: job.timestamp,
        offered_end: job.offered_end,
        snapshots: job.snapshots,
        prescanned,
        cancelled: false,
        restart: job.restart,
    });
}

#[cfg(test)]
mod tests {
    use super::{AsyncPatternBounds, Bands, PreScanJob, Timestamp, drain_worker};
    use crate::frame::TimeBase;
    use std::sync::Arc;

    #[test]
    fn a_replacement_worker_reuses_the_returned_scratch() {
        let pool = AsyncPatternBounds::new(2, 16, Arc::new(Bands::new(16)));
        let shared = &pool.shared;
        let job = |number| PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 25).unwrap(),
            },
            offered_end: None,
            snapshots: Vec::new(),
            plans: Vec::new(),
            limits: Arc::from([]),
            pixels: 256,
            restart: None,
        };
        // Hold both workers before either runs. The third job must wait.
        let mut first = shared.enqueue(job(1)).unwrap();
        let second = shared.enqueue(job(2)).unwrap();
        assert!(shared.enqueue(job(3)).is_none());
        first.prescan.dot_rows.push(42);
        drain_worker(shared, first);
        let replacement = shared.enqueue(job(4)).unwrap();
        assert_eq!(replacement.prescan.dot_rows, [42]);
        assert!(shared.enqueue(job(5)).is_none());
        drain_worker(shared, second);
        drain_worker(shared, replacement);
        let completed: Vec<_> = pool.rx.try_iter().map(|out| out.number).collect();
        assert_eq!(completed, [1, 2, 3, 4, 5]);
    }
}
