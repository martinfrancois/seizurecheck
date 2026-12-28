//! Work on the pixels of a frame in fixed horizontal bands, spread over
//! threads.
//!
//! A band is [`BAND_ROWS`] rows of the frame, the last band the rows left
//! over. The bands depend on the frame size only, never on the number of
//! threads, and the work on one band reads the planes of the frame and writes
//! the band's own pixels and nothing else. What each band returns comes back
//! in the order of the bands, and the caller combines it in that order. So a
//! result does not depend on how many threads ran or which thread took which
//! band. `docs/adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md` in the
//! repository says why the bands are rows and why 16.

use core::any::{Any, TypeId};
use core::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuildError, ThreadPoolBuilder};

/// Whether two slices are equal, like `==` but 64 elements at a time: `==` on slices calls
/// `memcmp`, which is a byte loop in musl.
#[inline]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "branch-free fold over each 64-element chunk; a lazy `||` adds a branch per element and stops the compiler vectorising it"
)]
pub(crate) fn same<T: Copy + PartialEq>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len()
        && a.chunks(64).zip(b.chunks(64)).all(|(x, y)| {
            !x.iter()
                .zip(y)
                .fold(false, |differs, (p, q)| differs | (p != q))
        })
}

type ScratchItem = Box<dyn Any + Send>;
type ScratchBucket = (TypeId, Vec<ScratchItem>);

#[repr(align(64))]
#[derive(Default)]
struct ScratchSlot {
    buckets: Mutex<Vec<ScratchBucket>>,
}

/// Reusable per-type worker scratch buffers owned by [`Bands`], sharded into
/// cache-line-aligned per-thread slots indexed by Rayon worker index so parallel
/// dispatches reuse warm allocations without global mutex contention.
struct ScratchPool {
    slots: Box<[ScratchSlot]>,
}

impl Default for ScratchPool {
    fn default() -> Self {
        Self::with_slots(1)
    }
}

impl core::fmt::Debug for ScratchPool {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ScratchPool")
            .field("slots", &self.slots.len())
            .finish_non_exhaustive()
    }
}

struct PooledScratch<'a, S: Send + 'static> {
    pool: &'a ScratchPool,
    slot: usize,
    value: Option<Box<S>>,
}

impl<S: Send + 'static> Drop for PooledScratch<'_, S> {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Some(value) = self.value.take()
        {
            self.pool.put(self.slot, value);
        }
    }
}

impl ScratchPool {
    fn with_slots(slot_count: usize) -> Self {
        let count = slot_count.max(1);
        let slots = (0..count)
            .map(|_| ScratchSlot::default())
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self { slots }
    }

    #[inline]
    fn current_slot(&self) -> usize {
        if self.slots.len() <= 1 {
            return 0;
        }
        let pool_slots = self.slots.len() - 1;
        rayon::current_thread_index().map_or(pool_slots, |i| i % pool_slots)
    }

    fn checkout<S: Send + 'static>(&self, init: &(impl Fn() -> S + Sync)) -> PooledScratch<'_, S> {
        let tid = TypeId::of::<S>();
        let slot = self.current_slot();
        let cached = {
            let mut guard = self.slots[slot]
                .buckets
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .iter_mut()
                .find(|(id, _)| *id == tid)
                .and_then(|(_, items)| items.pop())
        };
        let value = match cached {
            Some(boxed) => boxed.downcast::<S>().expect("scratch TypeId matches"),
            None => Box::new(init()),
        };
        PooledScratch {
            pool: self,
            slot,
            value: Some(value),
        }
    }

    fn put<S: Send + 'static>(&self, slot: usize, value: Box<S>) {
        let tid = TypeId::of::<S>();
        let mut guard = self.slots[slot]
            .buckets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, items)) = guard.iter_mut().find(|(id, _)| *id == tid) {
            items.push(value);
        } else {
            guard.push((tid, vec![value]));
        }
    }
}

/// The rows of a band.
pub(crate) const BAND_ROWS: usize = 16;

/// The bands of frames of one width, and the threads that work on them.
#[derive(Debug)]
pub(crate) struct Bands {
    /// The width of the frames, in pixels.
    width: usize,
    /// The pixels of a whole band.
    pixels: usize,
    /// The threads, or `None` to work on the calling thread alone.
    pool: Option<ThreadPool>,
    /// Reusable worker scratch buffers kept across [`Self::run_scratch`] calls.
    scratch: Arc<ScratchPool>,
}

impl Bands {
    /// Bands of frames `width` pixels wide, worked on by the calling thread
    /// alone.
    pub(crate) fn new(width: usize) -> Self {
        Self {
            width,
            pixels: width * BAND_ROWS,
            pool: None,
            scratch: Arc::new(ScratchPool::default()),
        }
    }

    /// Bands of frames `width` pixels wide, worked on by `threads` threads of
    /// their own while the calling thread waits. One thread is the calling
    /// thread itself, with no thread started.
    ///
    /// # Errors
    ///
    /// When the system does not start the threads.
    pub(crate) fn with_threads(
        width: usize,
        threads: NonZeroUsize,
    ) -> Result<Self, ThreadPoolBuildError> {
        let (pool, scratch) = if threads.get() == 1 {
            (None, Arc::new(ScratchPool::with_slots(1)))
        } else {
            let pool = ThreadPoolBuilder::new()
                .num_threads(threads.get())
                .build()?;
            let slots = pool.current_num_threads() + 1;
            (Some(pool), Arc::new(ScratchPool::with_slots(slots)))
        };
        Ok(Self {
            width,
            pixels: width * BAND_ROWS,
            pool,
            scratch,
        })
    }

    /// The width of the frames, in pixels.
    pub(crate) fn width(&self) -> usize {
        self.width
    }

    /// Whether work runs on the calling thread alone.
    pub(crate) fn is_single_threaded(&self) -> bool {
        self.pool.is_none()
    }

    /// The number of worker threads backing this band pool (`1` when single-threaded).
    pub(crate) fn thread_count(&self) -> usize {
        self.pool
            .as_ref()
            .map_or(1, rayon::ThreadPool::current_num_threads)
    }

    /// The bands of `plane`, a plane of the frame, in order. The last band
    /// may hold fewer rows.
    pub(crate) fn of<'a, T>(&self, plane: &'a [T]) -> core::slice::Chunks<'a, T> {
        plane.chunks(self.pixels)
    }

    /// The bands of `plane`, as [`Self::of`], to write.
    pub(crate) fn of_mut<'a, T>(&self, plane: &'a mut [T]) -> core::slice::ChunksMut<'a, T> {
        plane.chunks_mut(self.pixels)
    }

    /// The bands of `grid`, a grid over the frame whose rows hold
    /// `row_length` values, at least 1, in order. A band is [`BAND_ROWS`]
    /// rows of the grid, the last band the rows left over. An integral image
    /// has one value more per row than the frame has pixels, and the grid of
    /// a window's positions has fewer rows than the frame, so its bands are
    /// not the frame's bands of rows.
    pub(crate) fn of_grid<T>(grid: &[T], row_length: usize) -> core::slice::Chunks<'_, T> {
        grid.chunks(row_length * BAND_ROWS)
    }

    /// The bands of `grid`, as [`Self::of_grid`], to write.
    pub(crate) fn of_grid_mut<T>(
        grid: &mut [T],
        row_length: usize,
    ) -> core::slice::ChunksMut<'_, T> {
        grid.chunks_mut(row_length * BAND_ROWS)
    }

    /// The first row of the band at `index` in the order of the bands.
    pub(crate) fn first_row(index: usize) -> usize {
        index * BAND_ROWS
    }

    /// Calls `work` once per item of `jobs`, such as one item per band in
    /// the order of the bands, and returns what the calls returned, in the
    /// order of `jobs`.
    pub(crate) fn run<J, R>(&self, jobs: Vec<J>, work: impl Fn(J) -> R + Sync) -> Vec<R>
    where
        J: Send,
        R: Send,
    {
        if jobs.len() <= 1 {
            return jobs.into_iter().map(work).collect();
        }
        match &self.pool {
            None => jobs.into_iter().map(work).collect(),
            Some(pool) => pool.install(|| jobs.into_par_iter().map(&work).collect()),
        }
    }

    /// Like [`Self::run`], forcing single-item work-stealing granularity (`with_max_len(1)`) so
    /// faster cores seamlessly steal heavy per-frame tasks from slower cores.
    pub(crate) fn run_fine<J, R>(&self, jobs: Vec<J>, work: impl Fn(J) -> R + Sync) -> Vec<R>
    where
        J: Send,
        R: Send,
    {
        if jobs.len() <= 1 {
            return jobs.into_iter().map(work).collect();
        }
        match &self.pool {
            None => jobs.into_iter().map(work).collect(),
            Some(pool) => {
                pool.install(|| jobs.into_par_iter().with_max_len(1).map(&work).collect())
            }
        }
    }

    /// Like [`Self::run`], giving each worker thread reusable state created by
    /// `init` so per-job scratch allocations are avoided.
    pub(crate) fn run_init<J, S, R>(
        &self,
        jobs: Vec<J>,
        init: impl Fn() -> S + Sync + Send,
        work: impl Fn(&mut S, J) -> R + Sync,
    ) -> Vec<R>
    where
        J: Send,
        R: Send,
    {
        if jobs.len() <= 1 {
            let mut state = init();
            return jobs.into_iter().map(|job| work(&mut state, job)).collect();
        }
        match &self.pool {
            None => {
                let mut state = init();
                jobs.into_iter().map(|job| work(&mut state, job)).collect()
            }
            Some(pool) => pool.install(|| jobs.into_par_iter().map_init(init, &work).collect()),
        }
    }

    /// Like [`Self::run_scratch`], forcing single-item work-stealing granularity for heavy
    /// uneven band-persistent batches.
    pub(crate) fn run_scratch_fine<J, S, R>(
        &self,
        jobs: Vec<J>,
        allocate: impl Fn() -> S + Sync,
        work: impl Fn(&mut S, J) -> R + Sync,
    ) -> Vec<R>
    where
        J: Send,
        S: Send + 'static,
        R: Send,
    {
        if jobs.len() <= 1 {
            let mut state = self.scratch.checkout(&allocate);
            return jobs
                .into_iter()
                .map(|job| work(state.value.as_deref_mut().expect("checked out"), job))
                .collect();
        }
        match &self.pool {
            None => {
                let mut state = self.scratch.checkout(&allocate);
                jobs.into_iter()
                    .map(|job| work(state.value.as_deref_mut().expect("checked out"), job))
                    .collect()
            }
            Some(pool) => pool.install(|| {
                jobs.into_par_iter()
                    .with_max_len(1)
                    .map_init(
                        || self.scratch.checkout(&allocate),
                        |state, job| work(state.value.as_deref_mut().expect("checked out"), job),
                    )
                    .collect()
            }),
        }
    }

    /// Borrows scratch left by any previous job using the same type. Each job must
    /// reset or overwrite every field it reads, including dimensions and thresholds.
    /// `allocate` runs only when all buffers of this type are in use or none exists.
    /// Freeing the buffers each frame caused page faults on musl. See
    /// `docs/adr/0386-reuse-pattern-worker-buffers-across-frames.md`.
    pub(crate) fn run_scratch<J, S, R>(
        &self,
        jobs: Vec<J>,
        allocate: impl Fn() -> S + Sync,
        work: impl Fn(&mut S, J) -> R + Sync,
    ) -> Vec<R>
    where
        J: Send,
        S: Send + 'static,
        R: Send,
    {
        self.run_init(
            jobs,
            || self.scratch.checkout(&allocate),
            |state, job| work(state.value.as_deref_mut().expect("checked out"), job),
        )
    }

    /// Runs `work` inside the thread pool so nested dispatches run without external handoff.
    pub(crate) fn install<R: Send>(&self, work: impl FnOnce() -> R + Send) -> R {
        match &self.pool {
            None => work(),
            Some(pool) => pool.install(work),
        }
    }

    /// Spawns a fire-and-forget task onto the thread pool, or runs it inline when single-threaded.
    pub(crate) fn spawn(&self, work: impl FnOnce() + Send + 'static) {
        match &self.pool {
            None => work(),
            Some(pool) => pool.spawn(work),
        }
    }

    /// Calls `op` on the calling thread with a scope whose spawned work runs on the pool and ends
    /// before this returns, or with `None` when there is no pool.
    pub(crate) fn scope_in_place<'scope, R>(
        &self,
        op: impl FnOnce(Option<&rayon::Scope<'scope>>) -> R,
    ) -> R {
        match &self.pool {
            None => op(None),
            Some(pool) => pool.in_place_scope(|scope| op(Some(scope))),
        }
    }

    /// Runs `left` and `right` concurrently on the pool when multi-threaded,
    /// or sequentially on the calling thread when single-threaded.
    pub(crate) fn join<A, B, RA, RB>(&self, left: A, right: B) -> (RA, RB)
    where
        A: FnOnce() -> RA + Send,
        B: FnOnce() -> RB + Send,
        RA: Send,
        RB: Send,
    {
        match &self.pool {
            None => (left(), right()),
            Some(pool) => pool.join(left, right),
        }
    }

    /// Calls `work` once per band of `plane` with the index of the band's
    /// first pixel and the band's pixels, and returns what the calls
    /// returned, in the order of the bands.
    pub(crate) fn map<T, R>(
        &self,
        plane: &mut [T],
        work: impl Fn(usize, &mut [T]) -> R + Sync,
    ) -> Vec<R>
    where
        T: Send,
        R: Send,
    {
        let pixels = self.pixels;
        let jobs = self.of_mut(plane).enumerate().collect();
        self.run(jobs, |(band, of_band)| work(band * pixels, of_band))
    }

    /// Like [`Self::map`], for two planes of the same frame at once: `work`
    /// gets the same band of both.
    pub(crate) fn map_two<T, U, R>(
        &self,
        plane: &mut [T],
        other: &mut [U],
        work: impl Fn(usize, &mut [T], &mut [U]) -> R + Sync,
    ) -> Vec<R>
    where
        T: Send,
        U: Send,
        R: Send,
    {
        assert_eq!(plane.len(), other.len(), "two planes of one frame");
        let pixels = self.pixels;
        let jobs = self
            .of_mut(plane)
            .zip(self.of_mut(other))
            .enumerate()
            .collect();
        self.run(jobs, |(band, (of_band, other_of_band))| {
            work(band * pixels, of_band, other_of_band)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn threads(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).expect("at least one thread")
    }

    #[test]
    fn each_dispatch_initializes_its_workers_with_its_own_value() {
        for count in [1, 2] {
            let bands = Bands::with_threads(3, threads(count)).expect("threads");
            for initial in [1_u32, 2] {
                let found = bands.run_init(vec![()], || initial, |state, ()| *state);
                assert_eq!(found, [initial]);
            }
        }
    }

    #[test]
    fn a_nested_dispatch_has_its_own_scratch() {
        let bands = Bands::new(3);
        bands.run_scratch(vec![()], Vec::<u32>::new, |outer, ()| {
            outer.push(1);
            bands.run_scratch(vec![()], Vec::<u32>::new, |inner, ()| {
                inner.push(2);
                assert_eq!(inner, &[2]);
            });
            assert_eq!(outer, &[1]);
        });
    }

    #[test]
    fn an_unwinding_worker_discards_its_scratch() {
        let bands = Bands::new(3);
        bands.run_scratch(vec![()], Vec::<u32>::new, |state, ()| state.reserve(8));
        let reused = bands.run_scratch(vec![()], Vec::<u32>::new, |state, ()| state.capacity());
        assert!(reused[0] >= 8);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            bands.run_scratch(vec![()], Vec::<u32>::new, |state, ()| {
                state.push(1);
                panic!("worker failed");
            });
        }));
        assert!(failed.is_err());
        bands.run_scratch(vec![()], Vec::<u32>::new, |state, ()| {
            assert_eq!(state.capacity(), 0);
        });
    }

    #[test]
    fn the_bands_are_rows_of_the_frame_whatever_the_threads() {
        // 5 pixels wide and 35 rows: two whole bands and one of 3 rows.
        let mut plane = vec![0_usize; 5 * 35];
        for count in [1, 2, 3, 16] {
            let bands = Bands::with_threads(5, threads(count)).expect("threads");
            let found = bands.map(&mut plane, |first, band| (first, band.len()));
            assert_eq!(found, [(0, 80), (80, 80), (160, 15)]);
        }
    }

    #[test]
    fn a_grid_has_bands_of_its_own_rows() {
        // Rows of 6 values, 35 rows: two whole bands and one of 3 rows.
        let grid = vec![0_u32; 6 * 35];
        let lengths: Vec<usize> = Bands::of_grid(&grid, 6).map(<[u32]>::len).collect();
        assert_eq!(lengths, [96, 96, 18]);
    }

    #[test]
    fn without_threads_the_calling_thread_works_on_every_band() {
        let caller = std::thread::current().id();
        let mut plane = vec![0_u8; 3 * 50];
        for bands in [
            Bands::new(3),
            Bands::with_threads(3, threads(1)).expect("no thread to start"),
        ] {
            let workers = bands.map(&mut plane, |_, _| std::thread::current().id());
            assert_eq!(workers, [caller; 4]);
        }
    }

    #[test]
    fn each_band_writes_its_own_pixels() {
        for count in [1, 2, 3, 16] {
            let bands = Bands::with_threads(7, threads(count)).expect("threads");
            let mut plane = vec![0_usize; 7 * 40];
            let mut other = vec![0_u8; 7 * 40];
            bands.map_two(&mut plane, &mut other, |first, band, other_band| {
                for (offset, (pixel, other_pixel)) in band.iter_mut().zip(other_band).enumerate() {
                    *pixel = first + offset;
                    *other_pixel = u8::try_from((first + offset) % 251).expect("below 251");
                }
            });
            assert!(
                plane
                    .iter()
                    .enumerate()
                    .all(|(index, &pixel)| index == pixel)
            );
            assert!(
                other
                    .iter()
                    .enumerate()
                    .all(|(index, &pixel)| usize::from(pixel) == index % 251)
            );
        }
    }

    #[test]
    fn multithreaded_per_thread_scratch_reuses_and_isolates_buffers() {
        for count in [1, 2, 4, 8] {
            let bands = Bands::with_threads(16, threads(count)).expect("threads");
            for round in 0_usize..4 {
                let out = bands.run_scratch(
                    (0_usize..68).collect(),
                    || Vec::<usize>::with_capacity(16),
                    |buf, job| {
                        buf.clear();
                        buf.push(job + round * 100);
                        buf[0]
                    },
                );
                let expected: Vec<usize> = (0..68).map(|j| j + round * 100).collect();
                assert_eq!(out, expected);
            }
        }
    }
}
