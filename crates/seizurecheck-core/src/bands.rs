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

use core::num::NonZeroUsize;

use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuildError, ThreadPoolBuilder};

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
}

impl Bands {
    /// Bands of frames `width` pixels wide, worked on by the calling thread
    /// alone.
    pub(crate) fn new(width: usize) -> Self {
        Self {
            width,
            pixels: width * BAND_ROWS,
            pool: None,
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
        let pool = if threads.get() == 1 {
            None
        } else {
            Some(
                ThreadPoolBuilder::new()
                    .num_threads(threads.get())
                    .build()?,
            )
        };
        Ok(Self {
            pool,
            ..Self::new(width)
        })
    }

    /// The width of the frames, in pixels.
    pub(crate) fn width(&self) -> usize {
        self.width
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
        match &self.pool {
            None => jobs.into_iter().map(work).collect(),
            Some(pool) => pool.install(|| jobs.into_par_iter().map(&work).collect()),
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

    /// Makes `target` a copy of `source`, a plane of the frame, copying each band on the
    /// threads, so that the threads share the copy of a whole plane, see
    /// `docs/adr/0371-whole-frame-steps-of-the-flash-analysis-run-on-the-bands.md`.
    pub(crate) fn copy<T>(&self, source: &[T], target: &mut Vec<T>)
    where
        T: Copy + Default + Send + Sync,
    {
        target.resize(source.len(), T::default());
        self.map(target, |first, of_band| {
            of_band.copy_from_slice(&source[first..][..of_band.len()]);
        });
    }

    /// Sets every value of `plane`, a plane of the frame, to `value`, each band on the threads.
    pub(crate) fn fill<T>(&self, plane: &mut [T], value: T)
    where
        T: Copy + Send + Sync,
    {
        self.map(plane, |_, of_band| of_band.fill(value));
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
    fn a_copy_and_a_fill_reach_every_value_whatever_the_threads() {
        // Planes 5 pixels wide: no row, 3 rows (lower than one band), and 35 rows (two whole
        // bands and one of 3 rows). The target starts with 200 values, then with 3, longer and
        // then shorter than the source of 15 or 175 values, so that the copy takes the source's
        // length either way.
        for rows in [0, 3, 35] {
            let source: Vec<usize> = (0..5 * rows).map(|value| value * 7 + 1).collect();
            for count in [1, 2, 3, 16] {
                let bands = Bands::with_threads(5, threads(count)).expect("threads");
                for start in [vec![9; 5 * 40], vec![9; 3]] {
                    let mut target = start;
                    bands.copy(&source, &mut target);
                    assert_eq!(target, source, "a copy of {rows} rows on {count} threads");
                    bands.fill(&mut target, 4);
                    assert_eq!(
                        target,
                        vec![4; 5 * rows],
                        "a fill of {rows} rows on {count} threads"
                    );
                }
            }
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
}
