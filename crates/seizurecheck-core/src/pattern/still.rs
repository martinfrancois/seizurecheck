//! Whether the stripes around a tile kept their place and their contrast.
//!
//! The motion stage reads an edge at the first sample past the middle between two stripes. Lossy
//! compression changes the samples beside an edge from picture to picture, and where a sample
//! lies near that middle the edge reads a sample further along and back while the stripes stay
//! where they are. This stage measures what such changes leave alone: the sum of the grey code
//! values over the two half stripes that meet at an edge. A stripe that moves by a part of a
//! sample changes that sum by the same part of the difference between the two stripes, and a
//! change of the samples beside the edge that keeps the sum does not. Lines that move opposite
//! ways cancel in the sum of a tile, so the window of each edge is also read alone, against a
//! reference frame. The motion stage asks it which tiles to believe, see
//! `docs/adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md`.

use std::collections::VecDeque;
use std::sync::Arc;

use super::frame_map::{MapPixel, Tiles};
use crate::bands::{BAND_ROWS, Bands};

// `docs/adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md` has the
// measurements behind the constants below.

/// The surroundings of a tile reach this many tiles from it each way: 9 tiles by 9.
const REACH: usize = 4;

/// The surroundings speak for a tile when at least this many of their tiles hold rising edges
/// and as many hold falling ones. The place of that many tiles together is steadier than a
/// sixteenth of a sample in the encoded still stripes of issue 205.
const LEAST_TILES: u32 = 64;

/// One sample along a line, the unit of a place.
const SAMPLE: i64 = 1 << 16;

/// The edges of one kind in a tile are in place while they stay within half a sample: an edge
/// that moved less did not pass the sample it lies on.
const OWN_PLACE: i64 = SAMPLE / 2;

/// The edges of a tile's surroundings are in place while the mean of both kinds stays within a
/// sixteenth of a sample, half of the eighth that the smallest movement with a test makes.
const AROUND_PLACE: i64 = SAMPLE / 16;

/// A line changes axis when the stripes cross the other axis more than this many times as often,
/// so that stripes at 45 degrees, which cross both alike, keep the axis they have.
const AXIS_CHANGE: i64 = 2;

/// The contrast of an edge is shared among the pixels of its window in this many parts.
const SHARES: i64 = 1 << 8;

/// A step of a place is at most this, 256 samples. The sum of the steps of a series saturates.
const LARGEST_STEP: i64 = 1 << 24;

/// The edges of one kind in a tile jumped when the windows of at least one in this many of them,
/// by contrast, each show their edge half a sample or more from where it lay at the reference
/// frame. Lines that move opposite ways cancel in the sum of a tile. In the stationary encodes
/// of issue 205 no tile inside the pattern reaches one in 16.
const JUMPED_EDGES: i64 = 4;

const HELD: u8 = 1;
const LIGHT: u8 = 2;

/// The grey code value of a luminance: the largest whose grey is no brighter, and of the
/// brightest grey the lowest. Compression keeps sums of code values, and the photometric model
/// gave the detector luminance.
#[derive(Clone, Debug)]
pub(crate) struct GreyCodes {
    /// The luminance of the grey of each code value, which never falls as the code rises.
    levels: Vec<u32>,
    /// The lowest code value with the brightest grey. The HDR models give every code value
    /// above nominal white that grey.
    brightest: u16,
    /// A luminance shifted right by this many bits is its bucket.
    shift: u32,
    /// Per bucket, how many code values have a grey below the bucket's first luminance.
    below: Vec<u32>,
    /// Direct grey code per bucket when every luminance in the bucket maps to one code,
    /// or [`SLOW_BUCKET`] when the bucket straddles one or more thresholds.
    fast: Vec<u16>,
}

/// Sentinel in [`GreyCodes::fast`] indicating a bucket that requires checking [`GreyCodes::levels`].
const SLOW_BUCKET: u16 = 0x8000;

/// A luminance has at most this many bits of bucket, 4,096 buckets, so that a bucket of a gamma
/// curve holds few code values.
const BUCKET_BITS: u32 = 12;

impl GreyCodes {
    /// The codes of the greys `levels`, one per code value from 0 on, in units of 1/65,536
    /// cd/m2.
    pub(crate) fn new(levels: Vec<u32>) -> Self {
        let top = levels.iter().copied().max().unwrap_or(0);
        let shift = top.bit_width().saturating_sub(BUCKET_BITS);
        let below: Vec<u32> = (0..=(top >> shift) + 1)
            .map(|bucket| {
                let from = u64::from(bucket) << shift;
                let codes = levels.partition_point(|&level| u64::from(level) < from);
                u32::try_from(codes).expect("at most 65,536 code values")
            })
            .collect();
        let brightest =
            u16::try_from(levels.partition_point(|&level| level < top)).expect("a code value");
        let bucket_count = below.len() - 1;
        let fast = (0..bucket_count)
            .map(|bucket| {
                let from = usize::try_from(below[bucket]).expect("a code value");
                let to = usize::try_from(below[bucket + 1]).expect("a code value");
                if from == to || (from == 0 && to == 1) {
                    let code = u16::try_from(from.saturating_sub(1))
                        .expect("a code value")
                        .min(brightest);
                    if code < SLOW_BUCKET {
                        return code;
                    }
                }
                SLOW_BUCKET
            })
            .collect();
        Self {
            levels,
            brightest,
            shift,
            below,
            fast,
        }
    }

    #[inline]
    pub(crate) fn code(&self, luminance: u32) -> u16 {
        let bucket = usize::try_from(luminance >> self.shift).expect("a bucket");
        let Some(&entry) = self.fast.get(bucket) else {
            return self.brightest;
        };
        if entry < SLOW_BUCKET {
            return entry;
        }
        let from = usize::try_from(self.below[bucket]).expect("a code value");
        let to = usize::try_from(self.below[bucket + 1]).expect("a code value");
        let not_above = if to == from + 1 {
            from + usize::from(self.levels[from] <= luminance)
        } else {
            from + self.levels[from..to].partition_point(|&level| level <= luminance)
        };
        u16::try_from(not_above.saturating_sub(1))
            .expect("a code value")
            .min(self.brightest)
    }

    fn level(&self, code: u16) -> i64 {
        i64::from(self.levels[usize::from(code)])
    }
}

/// What the edges of one kind along one axis add up to in a tile.
#[derive(Clone, Copy, Debug, Default)]
struct Edges {
    /// How far the code values say the edges moved along the axis, times their contrast.
    moved: i64,
    /// The contrast of the edges, in [`SHARES`] per pixel of their windows.
    contrast: i64,
    /// The pixels of their windows.
    pixels: u32,
    /// The contrast of those whose own window shows them half a sample or more from where they
    /// lay at the reference frame.
    jumped: i64,
}

impl Edges {
    /// What one pixel of a window adds, as [`Read::edges_along`] gives it.
    fn of_pixel(moved: i64, share: i64, jumped: bool) -> Self {
        Self {
            moved,
            contrast: share,
            pixels: 1,
            jumped: if jumped { share } else { 0 },
        }
    }

    fn add(&mut self, other: &Self) {
        self.moved += other.moved;
        self.contrast += other.contrast;
        self.pixels += other.pixels;
        self.jumped += other.jumped;
    }

    fn sub(&mut self, other: &Self) {
        self.moved -= other.moved;
        self.contrast -= other.contrast;
        self.pixels -= other.pixels;
        self.jumped -= other.jumped;
    }

    /// Whether enough of the edges jumped, see [`JUMPED_EDGES`].
    fn jumped(&self) -> bool {
        self.jumped > 0 && JUMPED_EDGES * self.jumped >= self.contrast
    }

    /// How far the edges moved since the frame before, in [`SAMPLE`].
    fn step(&self) -> Option<i64> {
        (self.contrast > 0).then(|| {
            let step =
                i128::from(self.moved) * i128::from(SHARES * SAMPLE) / i128::from(self.contrast);
            i64::try_from(step.clamp(i128::from(-LARGEST_STEP), i128::from(LARGEST_STEP)))
                .expect("clamped")
        })
    }
}

/// What the held pixels of one polarity add up to in a tile.
#[derive(Clone, Copy, Debug, Default)]
struct Stripes {
    /// The change of their luminance since the frame before.
    changed: i64,
    pixels: u32,
}

impl Stripes {
    fn add(&mut self, other: &Self) {
        self.changed += other.changed;
        self.pixels += other.pixels;
    }

    fn sub(&mut self, other: &Self) {
        self.changed -= other.changed;
        self.pixels -= other.pixels;
    }
}

const AXES: usize = 2;
const KINDS: usize = 2;

/// The sums of a tile, or of a tile's surroundings.
#[derive(Clone, Copy, Debug, Default)]
struct Sums {
    /// Per axis, rows then columns, the falling and the rising edges.
    edges: [[Edges; KINDS]; AXES],
    /// The dark and the light stripes.
    stripes: [Stripes; 2],
}

impl Sums {
    fn add(&mut self, other: &Self) {
        for (edges, other) in self
            .edges
            .iter_mut()
            .flatten()
            .zip(other.edges.iter().flatten())
        {
            edges.add(other);
        }
        for (stripes, other) in self.stripes.iter_mut().zip(&other.stripes) {
            stripes.add(other);
        }
    }

    fn sub(&mut self, other: &Self) {
        for (edges, other) in self
            .edges
            .iter_mut()
            .flatten()
            .zip(other.edges.iter().flatten())
        {
            edges.sub(other);
        }
        for (stripes, other) in self.stripes.iter_mut().zip(&other.stripes) {
            stripes.sub(other);
        }
    }

    /// How far the light stripes brightened more than the dark ones since the frame before.
    fn step(&self) -> Option<i64> {
        let [dark, light] = self.stripes;
        (dark.pixels > 0 && light.pixels > 0).then(|| {
            light.changed / i64::from(light.pixels) - dark.changed / i64::from(dark.pixels)
        })
    }
}

/// The series a tile keeps of itself: the places of its falling and its rising edges and the
/// difference between its light and its dark stripes. Then those of its surroundings: the mean
/// place of both kinds of edge, and the difference.
const OWN_DIFFERENCE: usize = KINDS;
const AROUND_PLACE_SERIES: usize = OWN_DIFFERENCE + 1;
const AROUND_DIFFERENCE: usize = AROUND_PLACE_SERIES + 1;
const SERIES: usize = AROUND_DIFFERENCE + 1;

/// What a tile knows of one series at one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Known {
    /// Nothing to measure: no held edge of the kind, or no held stripe of one polarity.
    #[default]
    Absent,
    /// Its value at the frame.
    Value,
    /// Something to measure that the frame did not give: too few tiles, or no contrast.
    Unmeasured,
    /// Edges of the kind that jumped at the frame, see [`JUMPED_EDGES`].
    Jumped,
}

/// No axis: the tile holds no held pixel.
const NO_AXIS: u8 = u8::MAX;

/// The series of one tile at one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    /// The axis its edges are read along, rows 0 and columns 1, or [`NO_AXIS`].
    axis: u8,
    known: [Known; SERIES],
    /// The sums of the steps since the series began, places in [`SAMPLE`] and differences in
    /// units of 1/65,536 cd/m2.
    at: [i32; SERIES],
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            axis: NO_AXIS,
            known: [Known::Absent; SERIES],
            at: [0; SERIES],
        }
    }
}

/// The entries of every tile, kept once for consecutive frames with identical readings.
#[derive(Clone, Debug)]
struct Kept {
    /// The last frame with these readings.
    number: u32,
    tiles: Vec<Entry>,
}

/// What the stage shows of one tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Still {
    /// The edges of the tile, of its neighbours and of its surroundings stayed in place over
    /// the turn memory.
    pub(crate) in_place: bool,
    /// They stayed in place, and the light and the dark stripes kept their difference.
    pub(crate) unchanged: bool,
}

/// One frame as the stage reads it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Observed<'a> {
    pub(crate) number: u32,
    /// The frame map of the frame.
    pub(crate) map: &'a [MapPixel],
    /// Per pixel, the last frame at which it was a pattern pixel, 0 for none.
    pub(crate) last: &'a [u32],
    /// An absence since this frame is a gap, as for the time on screen.
    pub(crate) gap_from: u32,
    /// The oldest frame of the turn memory.
    pub(crate) memory_from: u32,
    /// The luminance of the frame, in units of 1/65,536 cd/m2.
    pub(crate) luminance: &'a [u32],
    /// The least change of the critical difference, in the same units.
    pub(crate) least_change: i64,
}

/// The pixels of one line of the frame: a row, or a column.
#[derive(Clone, Copy, Debug)]
struct Line {
    first: usize,
    stride: usize,
    length: usize,
}

impl Line {
    fn pixel(self, index: usize) -> usize {
        self.first + index * self.stride
    }
}

/// The code values of the frame and of the frame before, and the polarity of the held pixels.
#[derive(Clone, Copy, Debug)]
struct Read<'a> {
    held: &'a [u8],
    now: &'a [u16],
    before: &'a [u16],
    reference: &'a [u16],
}

impl Read<'_> {
    /// Calls `add` for every pixel in the window of an edge of `line` with the pixel, whether
    /// the edge rises, how far the pixel says the edge moved times the contrast, its share of
    /// the contrast, and whether the window shows the edge half a sample or more from where it
    /// lay at the reference frame. An edge lies where a run of held light pixels meets a run of
    /// held dark ones, and its window is the nearer half of both runs. The middle pixel of a
    /// run of odd length belongs to neither edge.
    #[cfg(test)]
    fn edges_along(self, line: Line, mut add: impl FnMut(usize, bool, i64, i64, bool)) {
        self.edges_along_indexed(line, |inside, rising, moved, share, jumped| {
            add(line.pixel(inside), rising, moved, share, jumped);
        });
    }

    fn edges_along_indexed(self, line: Line, mut add: impl FnMut(usize, bool, i64, i64, bool)) {
        let mut run_before = None;
        let mut index = 0;
        let mut pixel = line.first;
        while index < line.length {
            let polarity = self.held[pixel];
            if polarity == 0 {
                run_before = None;
                index += 1;
                pixel += line.stride;
                continue;
            }
            let start = index;
            while index < line.length && self.held[pixel] == polarity {
                index += 1;
                pixel += line.stride;
            }
            let run = index - start;
            if let Some(run_before) = run_before.replace(run) {
                let (from, to) = (start - run_before / 2, start + run / 2);
                if from == to {
                    continue;
                }
                let rising = polarity & LIGHT != 0;
                let first_pixel = line.pixel(from);
                let last_pixel = line.pixel(to - 1);
                let rise = i64::from(self.now[last_pixel]) - i64::from(self.now[first_pixel]);
                let contrast = if rising { rise } else { -rise };
                let share = contrast * SHARES / i64::try_from(to - from).expect("a window");
                let mut since_reference = 0_i64;
                let mut p = first_pixel;
                for _ in from..to {
                    since_reference += i64::from(self.now[p]) - i64::from(self.reference[p]);
                    p += line.stride;
                }
                let jumped = contrast > 0 && SAMPLE * since_reference.abs() >= OWN_PLACE * contrast;
                let mut p = first_pixel;
                for inside in from..to {
                    let change = i64::from(self.now[p]) - i64::from(self.before[p]);
                    let moved = if rising { -change } else { change };
                    add(inside, rising, moved, share, jumped);
                    p += line.stride;
                }
            }
        }
    }
}

/// The sums of a tile's surroundings, and how many of their tiles hold edges of each kind along
/// each axis.
#[derive(Clone, Copy, Debug, Default)]
struct Around {
    sums: Sums,
    tiles: [[u32; KINDS]; AXES],
}

impl Around {
    fn add_sums(&mut self, other: &Sums) {
        self.sums.add(other);
        for (tiles, edges) in self
            .tiles
            .iter_mut()
            .flatten()
            .zip(other.edges.iter().flatten())
        {
            *tiles += u32::from(edges.pixels > 0);
        }
    }

    fn sub_sums(&mut self, other: &Sums) {
        self.sums.sub(other);
        for (tiles, edges) in self
            .tiles
            .iter_mut()
            .flatten()
            .zip(other.edges.iter().flatten())
        {
            *tiles -= u32::from(edges.pixels > 0);
        }
    }

    fn add_around(&mut self, other: &Self) {
        self.sums.add(&other.sums);
        for (tiles, other) in self
            .tiles
            .iter_mut()
            .flatten()
            .zip(other.tiles.iter().flatten())
        {
            *tiles += *other;
        }
    }

    fn sub_around(&mut self, other: &Self) {
        self.sums.sub(&other.sums);
        for (tiles, other) in self
            .tiles
            .iter_mut()
            .flatten()
            .zip(other.tiles.iter().flatten())
        {
            *tiles -= *other;
        }
    }
}

/// State of the grey-code buffers (`before`, `now`) and repeat-frame sum cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodeState {
    /// No frame with held pixels has populated `now` yet.
    Empty,
    /// `now` holds the current frame's codes and `before` holds the prior frame's distinct codes.
    Distinct,
    /// `before == now`, and `sums`/`around` need recomputation for a repeat frame.
    RepeatPending,
    /// `before == now`, and `sums`/`around` hold the exact repeat-frame sums for the current
    /// `held` and `reference`.
    RepeatCached,
}

impl CodeState {
    const fn has_codes(self) -> bool {
        !matches!(self, Self::Empty)
    }

    const fn before_equals_now(self) -> bool {
        matches!(self, Self::RepeatPending | Self::RepeatCached)
    }
}

/// Reusable worker buffers for gathering one tile-column of the four stillness planes.
#[derive(Default)]
struct ColumnBuffers {
    held: Vec<u8>,
    now: Vec<u16>,
    before: Vec<u16>,
    reference: Vec<u16>,
}

impl ColumnBuffers {
    fn gather(
        &mut self,
        read: Read<'_>,
        width: usize,
        height: usize,
        col_start: usize,
        count: usize,
        before_equals_now: bool,
    ) -> Option<([bool; 128], usize)> {
        let need = count * height;
        if self.held.len() < need {
            self.held.resize(need, 0);
            self.now.resize(need, 0);
            self.reference.resize(need, 0);
        }
        if !before_equals_now && self.before.len() < need {
            self.before.resize(need, 0);
        }
        let held_slice = &mut self.held[..need];
        held_slice.fill(0);
        let now_slice = &mut self.now[..need];
        let ref_slice = &mut self.reference[..need];
        let mut col_has_held = [false; 128];
        let mut any_held = false;
        if before_equals_now {
            for row in 0..height {
                let row_off = row * width + col_start;
                let h_src = &read.held[row_off..row_off + count];
                if !h_src.iter().any(|&h| h != 0) {
                    continue;
                }
                let n_src = &read.now[row_off..row_off + count];
                let r_src = &read.reference[row_off..row_off + count];
                for k in 0..count {
                    let h = h_src[k];
                    if h != 0 {
                        let dst = k * height + row;
                        held_slice[dst] = h;
                        any_held = true;
                        if k < col_has_held.len() {
                            col_has_held[k] = true;
                        }
                        now_slice[dst] = n_src[k];
                        ref_slice[dst] = r_src[k];
                    }
                }
            }
        } else {
            let before_slice = &mut self.before[..need];
            for row in 0..height {
                let row_off = row * width + col_start;
                let h_src = &read.held[row_off..row_off + count];
                if !h_src.iter().any(|&h| h != 0) {
                    continue;
                }
                let n_src = &read.now[row_off..row_off + count];
                let b_src = &read.before[row_off..row_off + count];
                let r_src = &read.reference[row_off..row_off + count];
                for k in 0..count {
                    let h = h_src[k];
                    if h != 0 {
                        let dst = k * height + row;
                        held_slice[dst] = h;
                        any_held = true;
                        if k < col_has_held.len() {
                            col_has_held[k] = true;
                        }
                        now_slice[dst] = n_src[k];
                        before_slice[dst] = b_src[k];
                        ref_slice[dst] = r_src[k];
                    }
                }
            }
        }
        any_held.then_some((col_has_held, need))
    }
}

/// Whether the stripes around each tile kept their place and their contrast over the frames of
/// the turn memory.
#[derive(Clone, Debug)]
pub(crate) struct Stillness {
    tiles: Tiles,
    width: usize,
    grey: GreyCodes,
    /// Per pixel, [`HELD`] while it is a pattern pixel or was one a gap ago, with [`LIGHT`] when
    /// its stripe was light at its last showing.
    held: Vec<u8>,
    /// Whether any vertically adjacent pixels in `held` hold opposing non-zero polarities.
    held_has_vertical_edges: bool,
    /// Per band of [`BAND_ROWS`] rows, whether `held` currently has any non-zero pixel.
    band_has_held: Vec<bool>,
    /// Per tile column, whether any vertically adjacent pixels in `held` hold opposing
    /// non-zero polarities.
    col_tile_has_vert: Vec<bool>,
    /// The latest gap cutoff that preserves every held pixel absent from the map.
    hold_through: u32,
    /// The grey code values of the frame before and of the frame.
    before: Arc<Vec<u16>>,
    now: Arc<Vec<u16>>,
    /// State of `before`/`now` and the cached repeat-frame sums.
    code_state: CodeState,
    /// The code values of frame `reference_at`, the reference frame: the first frame with a
    /// held pixel after one with none, and then the first frame read after the reference has
    /// left the turn memory.
    reference: Arc<Vec<u16>>,
    pub(crate) reference_at: u32,
    sums: Vec<Sums>,
    /// Horizontal sliding-window scratch for [`Self::sum_around`].
    horiz_around: Vec<Around>,
    around: Vec<Around>,
    /// Precomputed tile index per column and tile row per row.
    col_tile: Vec<usize>,
    row_tile: Vec<usize>,
    /// The frames of the turn memory and the one before it, oldest first.
    frames: VecDeque<Kept>,
    /// The luminance floor used to classify the retained readings.
    last_floor: Option<i64>,
    /// The entries of frames that left the memory, for reuse.
    spare: Vec<Vec<Entry>>,
    /// Per tile and series, whether it stayed within its floor: scratch of [`Self::show`].
    within: Vec<[bool; SERIES]>,
    still: Vec<Still>,
    /// Reusable per-band row-sum scratch buffers kept across frames.
    row_parts: Vec<(usize, Vec<Sums>)>,
    /// Reusable per-tile-column vertical-edge scratch buffers kept across frames.
    col_parts: Vec<Vec<[Edges; KINDS]>>,
}

impl Stillness {
    /// The stage for frames of `pixels` pixels in rows of `width`, with the tiles `tiles` and
    /// the grey codes of the detector's photometric model.
    pub(crate) fn new(tiles: Tiles, width: usize, pixels: usize, grey: GreyCodes) -> Self {
        let height = pixels / width;
        Self {
            tiles,
            width,
            grey,
            held: vec![0; pixels],
            held_has_vertical_edges: false,
            band_has_held: vec![false; height.div_ceil(BAND_ROWS)],
            col_tile_has_vert: vec![false; tiles.columns],
            hold_through: 0,
            before: Arc::new(Vec::new()),
            now: Arc::new(Vec::new()),
            code_state: CodeState::Empty,
            reference: Arc::new(Vec::new()),
            reference_at: 0,
            sums: vec![Sums::default(); tiles.count()],
            horiz_around: vec![Around::default(); tiles.count()],
            around: vec![Around::default(); tiles.count()],
            col_tile: (0..width).map(|c| c / tiles.side).collect(),
            row_tile: (0..height).map(|r| r / tiles.side).collect(),
            frames: VecDeque::new(),
            last_floor: None,
            spare: Vec::new(),
            within: vec![[false; SERIES]; tiles.count()],
            still: vec![Still::default(); tiles.count()],
            row_parts: Vec::new(),
            col_parts: Vec::new(),
        }
    }

    /// What the stage shows of every tile at the frame observed last.
    pub(crate) fn still(&self) -> &[Still] {
        &self.still
    }

    /// Observes `frame` on the threads of `bands`. The sums are of whole numbers and add up the
    /// same in any order, so the result is the same on any number of threads.
    #[cfg(test)]
    pub(crate) fn observe(&mut self, frame: Observed<'_>, bands: &Bands) {
        self.observe_with_repeat(frame, false, bands);
    }

    /// Like [`Self::observe`], skipping code conversion and repeated sums when
    /// `same_luminance` indicates the luminance plane matches the frame before.
    #[cfg(test)]
    pub(crate) fn observe_with_repeat(
        &mut self,
        frame: Observed<'_>,
        same_luminance: bool,
        bands: &Bands,
    ) {
        self.observe_with_repeat_and_grey(frame, same_luminance, None, bands);
    }

    /// Like [`Self::observe_with_repeat`], accepting an optional precomputed grey-code plane
    /// shared across detectors on the same photometric model.
    pub(crate) fn observe_with_repeat_and_grey(
        &mut self,
        frame: Observed<'_>,
        same_luminance: bool,
        grey_codes: Option<&Arc<Vec<u16>>>,
        bands: &Bands,
    ) {
        let mut expired = false;
        // The step at the oldest frame of the memory needs the frame before it.
        while self
            .frames
            .front()
            .is_some_and(|kept| kept.number + 1 < frame.memory_from)
        {
            expired = true;
            self.spare
                .extend(self.frames.pop_front().map(|kept| kept.tiles));
        }
        let (any_held, held_changed) = if same_luminance && frame.gap_from <= self.hold_through {
            (self.code_state.has_codes(), false)
        } else {
            self.hold(frame, bands)
        };
        if !any_held {
            self.code_state = CodeState::Empty;
            self.spare
                .extend(self.frames.drain(..).map(|kept| kept.tiles));
            self.still.fill(Still::default());
            return;
        }
        if same_luminance && self.code_state.has_codes() {
            if !self.code_state.before_equals_now() {
                self.before = Arc::clone(&self.now);
                self.code_state = CodeState::RepeatPending;
            }
            if held_changed || self.code_state != CodeState::RepeatCached {
                self.sum(bands);
                self.sum_around();
                self.code_state = CodeState::RepeatCached;
            }
            if self.renew_reference(frame) {
                self.code_state = CodeState::RepeatPending;
            }
        } else {
            self.read_codes(frame, grey_codes, bands);
            self.sum(bands);
            self.renew_reference(frame);
            self.sum_around();
            if self.code_state == CodeState::RepeatCached {
                self.code_state = CodeState::RepeatPending;
            }
        }
        let new_reading = self.keep(frame.number);
        if new_reading || expired || self.last_floor != Some(frame.least_change) {
            self.show(frame.least_change, bands);
            self.last_floor = Some(frame.least_change);
        }
    }

    /// Holds the polarity of every pattern pixel, and of every pixel that was one a gap ago:
    /// compression can hide a pattern from the frame map for a frame or two while the stripes
    /// stay where they are. Returns `(any_held, held_changed)`.
    fn hold(&mut self, frame: Observed<'_>, bands: &Bands) -> (bool, bool) {
        let width = self.width;
        let tiles = self.tiles;
        let height = self.held.len() / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        self.band_has_held.resize(num_bands, false);
        self.col_tile_has_vert.resize(tiles.columns, false);
        let jobs: Vec<_> = bands
            .of_mut(&mut self.held)
            .zip(bands.of(frame.map))
            .zip(bands.of(frame.last))
            .zip(self.band_has_held.iter().copied())
            .collect();
        let flags = bands.run(jobs, |(((held, map), last), had_held)| {
            if !had_held && !map.iter().any(|m| m.pairs != 0) {
                return (false, false, u32::MAX, Vec::new());
            }
            let mut any = false;
            let mut changed = false;
            let mut hold_through = u32::MAX;
            for ((held, map), &last) in held.iter_mut().zip(map).zip(last) {
                let prev = *held;
                if map.pairs != 0 {
                    *held = HELD | if map.light() { LIGHT } else { 0 };
                } else if last == 0 || last + 1 < frame.gap_from {
                    *held = 0;
                } else if *held != 0 {
                    hold_through = hold_through.min(last + 1);
                }
                any |= *held != 0;
                changed |= *held != prev;
            }
            let mut col_vert = Vec::new();
            if any {
                col_vert.resize(tiles.columns, false);
                let mut rows = held.chunks_exact(width);
                if let Some(mut prev_row) = rows.next() {
                    for row in rows {
                        if row != prev_row {
                            for (tc, (r_chunk, p_chunk)) in row
                                .chunks(tiles.side)
                                .zip(prev_row.chunks(tiles.side))
                                .enumerate()
                            {
                                if !col_vert[tc]
                                    && r_chunk
                                        .iter()
                                        .zip(p_chunk)
                                        .any(|(&a, &b)| a != 0 && b != 0 && a != b)
                                {
                                    col_vert[tc] = true;
                                }
                            }
                        }
                        prev_row = row;
                    }
                }
            }
            (any, changed, hold_through, col_vert)
        });
        let mut any = false;
        let mut changed = false;
        let mut hold_through = u32::MAX;
        self.col_tile_has_vert.fill(false);
        for (band, (a, c, until, col_vert)) in flags.into_iter().enumerate() {
            self.band_has_held[band] = a;
            any |= a;
            changed |= c;
            hold_through = hold_through.min(until);
            for (dst, src) in self.col_tile_has_vert.iter_mut().zip(col_vert) {
                *dst |= src;
            }
        }
        self.hold_through = if num_bands == 0 { 0 } else { hold_through };
        if any {
            for boundary in (BAND_ROWS..height).step_by(BAND_ROWS) {
                let band_above = boundary / BAND_ROWS - 1;
                let band_below = boundary / BAND_ROWS;
                if !self.band_has_held[band_above] || !self.band_has_held[band_below] {
                    continue;
                }
                let above = &self.held[(boundary - 1) * width..boundary * width];
                let below = &self.held[boundary * width..(boundary + 1) * width];
                if above != below {
                    for (tc, (a_chunk, b_chunk)) in above
                        .chunks(tiles.side)
                        .zip(below.chunks(tiles.side))
                        .enumerate()
                    {
                        if !self.col_tile_has_vert[tc]
                            && a_chunk
                                .iter()
                                .zip(b_chunk)
                                .any(|(&a, &b)| a != 0 && b != 0 && a != b)
                        {
                            self.col_tile_has_vert[tc] = true;
                        }
                    }
                }
            }
        }
        self.held_has_vertical_edges = self.col_tile_has_vert.iter().any(|&v| v);
        (any, changed)
    }

    fn read_codes(
        &mut self,
        frame: Observed<'_>,
        grey_codes: Option<&Arc<Vec<u16>>>,
        bands: &Bands,
    ) {
        if let Some(precomputed) = grey_codes {
            self.before = core::mem::replace(&mut self.now, Arc::clone(precomputed));
            if self.code_state.has_codes() {
                self.code_state = CodeState::Distinct;
            } else {
                // Nothing was held at the frame before: no pixel changed since.
                self.before = Arc::clone(&self.now);
                self.code_state = CodeState::RepeatPending;
                self.reference = Arc::clone(&self.now);
                self.reference_at = frame.number;
            }
            return;
        }
        core::mem::swap(&mut self.before, &mut self.now);
        let grey = &self.grey;
        let width = self.width;
        let now_vec = Arc::make_mut(&mut self.now);
        if now_vec.len() != frame.luminance.len() {
            now_vec.resize(frame.luminance.len(), 0);
        }
        let jobs = bands
            .of_mut(now_vec.as_mut_slice())
            .zip(bands.of(frame.luminance))
            .collect();
        bands.run(jobs, |(codes, luminance)| {
            let mut prev_lum: Option<&[u32]> = None;
            let mut prev_code_start = 0;
            for row_idx in 0..luminance.len() / width {
                let start = row_idx * width;
                let lum_row = &luminance[start..start + width];
                if prev_lum == Some(lum_row) {
                    codes.copy_within(prev_code_start..prev_code_start + width, start);
                    continue;
                }
                let code_row = &mut codes[start..start + width];
                for (code, &lum) in code_row.iter_mut().zip(lum_row) {
                    *code = grey.code(lum);
                }
                prev_lum = Some(lum_row);
                prev_code_start = start;
            }
        });
        if self.code_state.has_codes() {
            self.code_state = CodeState::Distinct;
        } else {
            // Nothing was held at the frame before: no pixel changed since.
            self.before = Arc::clone(&self.now);
            self.code_state = CodeState::RepeatPending;
            self.reference = Arc::clone(&self.now);
            self.reference_at = frame.number;
        }
    }

    /// Makes the frame the reference frame once the reference has left the turn memory. The
    /// frame was read against the old reference first, so a jump at this frame shows.
    /// Returns whether the reference was renewed.
    fn renew_reference(&mut self, frame: Observed<'_>) -> bool {
        if self.reference_at < frame.memory_from {
            self.reference = Arc::clone(&self.now);
            self.reference_at = frame.number;
            true
        } else {
            false
        }
    }

    /// Sums the edges along rows and columns and the stripes of every tile.
    fn sum(&mut self, bands: &Bands) {
        let tiles = self.tiles;
        let width = self.width;
        let height = self.held.len() / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        self.row_parts.resize_with(num_bands, || (0, Vec::new()));
        if self.held_has_vertical_edges {
            self.col_parts.resize_with(tiles.columns, Vec::new);
        }
        let read = Read {
            held: &self.held,
            now: &self.now,
            before: &self.before,
            reference: &self.reference,
        };
        let grey = &self.grey;
        let col_tile = &self.col_tile;
        let row_tile = &self.row_tile;
        let before_equals_now = self.code_state.before_equals_now();
        let has_vertical = self.held_has_vertical_edges;
        let band_has_held = &self.band_has_held;
        let col_tile_has_vert = &self.col_tile_has_vert;
        let row_parts = &mut self.row_parts;
        let col_parts = &mut self.col_parts;
        // Run the independent row-band and column-tile passes concurrently on the pool.
        let (active_rows, active_cols) = bands.join(
            || {
                sum_rows_into(
                    read,
                    tiles,
                    width,
                    height,
                    grey,
                    col_tile,
                    row_tile,
                    band_has_held,
                    before_equals_now,
                    row_parts,
                    bands,
                )
            },
            || {
                if has_vertical {
                    sum_columns_into(
                        read,
                        tiles,
                        width,
                        height,
                        row_tile,
                        col_tile_has_vert,
                        before_equals_now,
                        col_parts,
                        bands,
                    )
                } else {
                    Vec::new()
                }
            },
        );
        self.sums.fill(Sums::default());
        for ((first, part), active) in self.row_parts.iter().zip(active_rows) {
            if !active {
                continue;
            }
            for (sums, part) in self.sums[*first..].iter_mut().zip(part) {
                sums.add(part);
            }
        }
        for (tile_column, (part, active)) in self.col_parts.iter().zip(active_cols).enumerate() {
            if !active {
                continue;
            }
            for (tile_row, part) in part.iter().enumerate() {
                let sums = &mut self.sums[tile_row * tiles.columns + tile_column];
                for (edges, part) in sums.edges[1].iter_mut().zip(part) {
                    edges.add(part);
                }
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "read planes, geometry, lookup tables, repeat flag, reusable band outputs and pool"
)]
fn sum_rows_into(
    read: Read<'_>,
    tiles: Tiles,
    width: usize,
    height: usize,
    grey: &GreyCodes,
    col_tile: &[usize],
    row_tile: &[usize],
    band_has_held: &[bool],
    before_equals_now: bool,
    row_parts: &mut [(usize, Vec<Sums>)],
    bands: &Bands,
) -> Vec<bool> {
    let jobs: Vec<_> = row_parts.iter_mut().enumerate().collect();
    bands.run_scratch(
        jobs,
        || vec![Sums::default(); tiles.columns],
        |row_sums, (band, (first_out, part))| {
            if !band_has_held[band] {
                return false;
            }
            let rows = Bands::first_row(band)..(Bands::first_row(band) + BAND_ROWS).min(height);
            if row_sums.len() != tiles.columns {
                row_sums.resize(tiles.columns, Sums::default());
            }
            let first = tiles.of(0, rows.start);
            *first_out = first;
            let need = tiles.of(width - 1, rows.end - 1) + 1 - first;
            part.resize(need, Sums::default());
            part.fill(Sums::default());
            let mut prev_row_start: Option<usize> = None;
            let mut row_has_held = false;
            for row in rows {
                let row_tile_offset = row_tile[row] * tiles.columns - first;
                let row_start = row * width;
                let held_row = &read.held[row_start..row_start + width];
                let same_as_prev = prev_row_start.is_some_and(|prev| {
                    read.held[prev..prev + width] == *held_row
                        && (!row_has_held
                            || (read.now[prev..prev + width]
                                == read.now[row_start..row_start + width]
                                && (before_equals_now
                                    || read.before[prev..prev + width]
                                        == read.before[row_start..row_start + width])
                                && read.reference[prev..prev + width]
                                    == read.reference[row_start..row_start + width]))
                });
                if same_as_prev {
                    if row_has_held {
                        for (dst, src) in part[row_tile_offset..].iter_mut().zip(row_sums.iter()) {
                            dst.add(src);
                        }
                    }
                    continue;
                }
                let next_might_match = row + 1 < height
                    && (row + 1) < (Bands::first_row(band) + BAND_ROWS).min(height)
                    && {
                        let next_start = (row + 1) * width;
                        read.held[next_start] == held_row[0]
                            && read.now[next_start] == read.now[row_start]
                    };
                let target: &mut [Sums] = if next_might_match {
                    row_sums.fill(Sums::default());
                    row_sums.as_mut_slice()
                } else {
                    &mut part[row_tile_offset..row_tile_offset + tiles.columns]
                };
                row_has_held = false;
                if before_equals_now {
                    for (column, &h) in held_row.iter().enumerate() {
                        if h == 0 {
                            continue;
                        }
                        row_has_held = true;
                        let light = usize::from(h & LIGHT != 0);
                        target[col_tile[column]].stripes[light].pixels += 1;
                    }
                } else {
                    let now_row = &read.now[row_start..row_start + width];
                    let before_row = &read.before[row_start..row_start + width];
                    for column in 0..width {
                        let h = held_row[column];
                        if h == 0 {
                            continue;
                        }
                        row_has_held = true;
                        let light = usize::from(h & LIGHT != 0);
                        let stripes = &mut target[col_tile[column]].stripes[light];
                        stripes.changed +=
                            grey.level(now_row[column]) - grey.level(before_row[column]);
                        stripes.pixels += 1;
                    }
                }
                if row_has_held {
                    let line = Line {
                        first: row_start,
                        stride: 1,
                        length: width,
                    };
                    read.edges_along_indexed(line, |column, rising, moved, share, jumped| {
                        target[col_tile[column]].edges[0][usize::from(rising)]
                            .add(&Edges::of_pixel(moved, share, jumped));
                    });
                }
                if next_might_match {
                    if row_has_held {
                        for (dst, src) in part[row_tile_offset..].iter_mut().zip(row_sums.iter()) {
                            dst.add(src);
                        }
                    }
                    prev_row_start = Some(row_start);
                } else {
                    prev_row_start = None;
                }
            }
            true
        },
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "read planes, geometry, row tile lookup, active column mask, repeat flag, reusable column outputs and pool"
)]
fn sum_columns_into(
    read: Read<'_>,
    tiles: Tiles,
    width: usize,
    height: usize,
    row_tile: &[usize],
    col_tile_has_vert: &[bool],
    before_equals_now: bool,
    col_parts: &mut [Vec<[Edges; KINDS]>],
    bands: &Bands,
) -> Vec<bool> {
    let jobs: Vec<_> = col_parts.iter_mut().enumerate().collect();
    // Gather each tile-column's columns in row order into reusable worker buffers
    // so all 4 planes (`held`, `now`, `before`, `reference`) hit L1/L2 cache.
    bands.run_scratch(
        jobs,
        || {
            (
                ColumnBuffers::default(),
                vec![[Edges::default(); KINDS]; tiles.rows],
            )
        },
        |(bufs, col_edges), (tile_column, part)| {
            if !col_tile_has_vert[tile_column] {
                return false;
            }
            let col_start = tile_column * tiles.side;
            let count = ((tile_column + 1) * tiles.side).min(width) - col_start;
            let Some((col_has_held, need)) =
                bufs.gather(read, width, height, col_start, count, before_equals_now)
            else {
                return false;
            };
            if col_edges.len() != tiles.rows {
                col_edges.resize(tiles.rows, [Edges::default(); KINDS]);
            }
            part.resize(tiles.rows, [Edges::default(); KINDS]);
            part.fill([Edges::default(); KINDS]);
            let held_slice = &bufs.held[..need];
            let now_slice = &bufs.now[..need];
            let ref_slice = &bufs.reference[..need];
            let before_read: &[u16] = if before_equals_now {
                now_slice
            } else {
                &bufs.before[..need]
            };
            let col_read = Read {
                held: held_slice,
                now: now_slice,
                before: before_read,
                reference: ref_slice,
            };
            let mut prev_k: Option<usize> = None;
            for k in 0..count {
                if k < col_has_held.len() && !col_has_held[k] {
                    continue;
                }
                let cur = k * height..(k + 1) * height;
                let same_as_prev = prev_k.is_some_and(|pk| {
                    let prev = pk * height..(pk + 1) * height;
                    held_slice[prev.clone()] == held_slice[cur.clone()]
                        && now_slice[prev.clone()] == now_slice[cur.clone()]
                        && (before_equals_now
                            || before_read[prev.clone()] == before_read[cur.clone()])
                        && ref_slice[prev] == ref_slice[cur]
                });
                if !same_as_prev {
                    col_edges.fill([Edges::default(); KINDS]);
                    let line = Line {
                        first: k * height,
                        stride: 1,
                        length: height,
                    };
                    col_read.edges_along_indexed(line, |row, rising, moved, share, jumped| {
                        col_edges[row_tile[row]][usize::from(rising)]
                            .add(&Edges::of_pixel(moved, share, jumped));
                    });
                    prev_k = Some(k);
                }
                for (dst, src) in part.iter_mut().zip(col_edges.iter()) {
                    for (d, s) in dst.iter_mut().zip(src) {
                        d.add(s);
                    }
                }
            }
            true
        },
    )
}

impl Stillness {
    /// Sums the tiles within [`REACH`] of every tile via a two-pass separable
    /// sliding window (horizontal then vertical).
    fn sum_around(&mut self) {
        let (columns, rows) = (self.tiles.columns, self.tiles.rows);
        if columns == 0 || rows == 0 {
            return;
        }
        let sums = &self.sums;
        for row in 0..rows {
            let src = &sums[row * columns..(row + 1) * columns];
            let dst = &mut self.horiz_around[row * columns..(row + 1) * columns];
            let mut acc = Around::default();
            for s in &src[..(REACH + 1).min(columns)] {
                acc.add_sums(s);
            }
            for col in 0..columns {
                dst[col] = acc;
                if col >= REACH {
                    acc.sub_sums(&src[col - REACH]);
                }
                if col + REACH + 1 < columns {
                    acc.add_sums(&src[col + REACH + 1]);
                }
            }
        }
        let mut col_acc = vec![Around::default(); columns];
        for row in 0..(REACH + 1).min(rows) {
            let src = &self.horiz_around[row * columns..(row + 1) * columns];
            for (acc, s) in col_acc.iter_mut().zip(src) {
                acc.add_around(s);
            }
        }
        for row in 0..rows {
            self.around[row * columns..(row + 1) * columns].copy_from_slice(&col_acc);
            if row >= REACH {
                let leaving =
                    &self.horiz_around[(row - REACH) * columns..(row - REACH + 1) * columns];
                for (acc, s) in col_acc.iter_mut().zip(leaving) {
                    acc.sub_around(s);
                }
            }
            if row + REACH + 1 < rows {
                let entering =
                    &self.horiz_around[(row + REACH + 1) * columns..(row + REACH + 2) * columns];
                for (acc, s) in col_acc.iter_mut().zip(entering) {
                    acc.add_around(s);
                }
            }
        }
    }

    /// Keeps the series of every tile at frame `number`. Returns whether the readings changed.
    fn keep(&mut self, number: u32) -> bool {
        let mut entries = self.spare.pop().unwrap_or_default();
        entries.clear();
        entries.resize(self.tiles.count(), Entry::default());
        let before = self.frames.back().map(|kept| kept.tiles.as_slice());
        for (tile, entry) in entries.iter_mut().enumerate() {
            let (own, around) = (&self.sums[tile], &self.around[tile]);
            if own.stripes.iter().all(|stripes| stripes.pixels == 0) {
                continue;
            }
            let before = before.map(|entries| entries[tile]).unwrap_or_default();
            let axis = axis(&around.sums, before.axis);
            entry.axis = u8::try_from(axis).expect("an axis");
            let continued = before.axis == entry.axis;
            let mut put = |series: usize, present: bool, step: Option<i64>| {
                if !present {
                    return;
                }
                let from = if continued && before.known[series] != Known::Absent {
                    before.at[series]
                } else {
                    0
                };
                let step = step.map(|step| {
                    i32::try_from(step.clamp(-LARGEST_STEP, LARGEST_STEP)).expect("clamped")
                });
                entry.known[series] = step.map_or(Known::Unmeasured, |_| Known::Value);
                entry.at[series] = from.saturating_add(step.unwrap_or(0));
            };
            for (kind, edges) in own.edges[axis].iter().enumerate() {
                put(kind, edges.pixels > 0, edges.step());
            }
            put(
                OWN_DIFFERENCE,
                own.stripes.iter().all(|stripes| stripes.pixels > 0),
                own.step(),
            );
            let edges = &around.sums.edges[axis];
            let enough = around.tiles[axis].iter().all(|&tiles| tiles >= LEAST_TILES);
            // A change of the level of whole stripes moves the two kinds of edge opposite ways
            // by the same amount, and their mean stays.
            let place = edges[0]
                .step()
                .zip(edges[1].step())
                .filter(|_| enough)
                .map(|(falling, rising)| i64::midpoint(falling, rising));
            put(
                AROUND_PLACE_SERIES,
                edges.iter().all(|edges| edges.pixels > 0),
                place,
            );
            put(
                AROUND_DIFFERENCE,
                around.sums.stripes.iter().all(|stripes| stripes.pixels > 0),
                around.sums.step(),
            );
            for (known, edges) in entry.known.iter_mut().zip(&own.edges[axis]) {
                if edges.jumped() {
                    *known = Known::Jumped;
                }
            }
        }
        if let Some(previous) = self.frames.back_mut()
            && previous.tiles == entries
        {
            previous.number = number;
            self.spare.push(entries);
            return false;
        }
        self.frames.push_back(Kept {
            number,
            tiles: entries,
        });
        true
    }
}

/// Whether each series of `tile` stayed within its floor since the tile last had nothing
/// to measure, over the frames kept — evaluated in one pass over the frame history.
fn stayed_within_all(
    frames: &VecDeque<Kept>,
    tile: usize,
    floors: [i64; SERIES],
) -> [bool; SERIES] {
    let newest = frames.back().expect("a frame was kept").tiles[tile];
    let mut result = [false; SERIES];
    let mut low = [i32::MAX; SERIES];
    let mut high = [i32::MIN; SERIES];
    let mut active = 0_u8;
    for (series, slot) in result.iter_mut().enumerate() {
        match newest.known[series] {
            Known::Absent => {
                *slot = series < OWN_DIFFERENCE;
            }
            Known::Unmeasured | Known::Jumped => {}
            Known::Value => {
                active |= 1 << series;
            }
        }
    }
    if active == 0 {
        return result;
    }
    let mut undecided = active;
    for kept in frames.iter().rev() {
        let entry = &kept.tiles[tile];
        let same_axis = entry.axis == newest.axis;
        let mut bits = undecided;
        while bits != 0 {
            let series = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            match entry.known[series] {
                Known::Absent => {
                    undecided &= !(1 << series);
                }
                Known::Value if same_axis => {
                    low[series] = low[series].min(entry.at[series]);
                    high[series] = high[series].max(entry.at[series]);
                }
                _ => {
                    undecided &= !(1 << series);
                    active &= !(1 << series);
                }
            }
        }
        if undecided == 0 {
            break;
        }
    }
    while active != 0 {
        let series = active.trailing_zeros() as usize;
        active &= active - 1;
        result[series] = i64::from(high[series]) - i64::from(low[series]) < floors[series];
    }
    result
}

impl Stillness {
    /// Shows which tiles are still at the newest frame kept.
    fn show(&mut self, least_change: i64, bands: &Bands) {
        let floors = [
            OWN_PLACE,
            OWN_PLACE,
            least_change,
            AROUND_PLACE,
            least_change,
        ];
        let mut within = core::mem::take(&mut self.within);
        let newest = &self.frames.back().expect("a frame was kept").tiles;
        let frames = &self.frames;
        let jobs = within.chunks_mut(64).enumerate().collect();
        bands.run(jobs, |(chunk_index, chunk)| {
            let base = chunk_index * 64;
            for (offset, within) in chunk.iter_mut().enumerate() {
                let tile = base + offset;
                *within = if newest[tile].axis == NO_AXIS {
                    [false; SERIES]
                } else {
                    stayed_within_all(frames, tile, floors)
                };
            }
        });
        for (tile, still) in self.still.iter_mut().enumerate() {
            *still = Still::default();
            if newest[tile].axis == NO_AXIS {
                continue;
            }
            // The tile and its neighbours that hold a pattern, as the edges a tile reads.
            let near = || {
                core::iter::once(tile)
                    .chain(self.tiles.neighbours(tile).map(|(_, near)| near))
                    .filter(|&near| newest[near].axis != NO_AXIS)
                    .map(|near| &within[near])
            };
            still.in_place = within[tile][AROUND_PLACE_SERIES]
                && near().all(|within| within[..KINDS].iter().all(|&within| within));
            still.unchanged = still.in_place
                && within[tile][AROUND_DIFFERENCE]
                && near().all(|within| within[OWN_DIFFERENCE]);
        }
        self.within = within;
    }
}

/// The axis the edges around a tile are read along, rows 0 or columns 1: the one the stripes
/// cross more often, and the axis `before` until they cross the other [`AXIS_CHANGE`] times as
/// often.
fn axis(around: &Sums, before: u8) -> usize {
    let crossed =
        |axis: usize| -> i64 { around.edges[axis].iter().map(|edges| edges.contrast).sum() };
    let (rows, columns) = (crossed(0), crossed(1));
    usize::from(match before {
        0 => columns > AXIS_CHANGE * rows,
        1 => rows <= AXIS_CHANGE * columns,
        _ => columns > rows,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        Edges, GreyCodes, HELD, KINDS, Known, LIGHT, Line, NO_AXIS, Observed, Read, SAMPLE, Still,
        Stillness, Sums, axis,
    };
    use crate::bands::Bands;
    use crate::pattern::frame_map::{MapPixel, Tiles};

    /// The greys of 8-bit code values on a curve that bends as a display's does: the square of
    /// the code value.
    fn grey() -> GreyCodes {
        GreyCodes::new((0..256).map(|code| code * code * 200).collect())
    }

    #[test]
    fn a_luminance_reads_as_the_code_value_whose_grey_is_no_brighter() {
        let grey = grey();
        for code in 0..=255_u16 {
            let level = u32::from(code) * u32::from(code) * 200;
            assert_eq!(grey.code(level), code);
            assert_eq!(grey.code(level + 1), code);
        }
        assert_eq!(grey.code(u32::MAX), 255);
        // Limited range: every code value below black has the grey of black.
        let limited = GreyCodes::new(
            (0_u32..256)
                .map(|code| code.saturating_sub(16) * 9)
                .collect(),
        );
        assert_eq!(limited.code(0), 16);
        assert_eq!(limited.code(9), 17);
        // An HDR model: every code value above white has the grey of white.
        let clipped = GreyCodes::new((0_u32..256).map(|code| code.min(235) * 9).collect());
        assert_eq!(clipped.code(234 * 9), 234);
        assert_eq!(clipped.code(235 * 9), 235);
    }

    #[test]
    fn an_edge_jumped_when_its_window_shows_it_half_a_sample_from_the_reference() {
        let held = [DARK, DARK, DARK, DARK, BRIGHT, BRIGHT, BRIGHT, BRIGHT];
        let reference = [0, 0, 0, 0, 100, 100, 100, 100];
        let jumped = |now: [u16; 8]| {
            let line = Line {
                first: 0,
                stride: 1,
                length: held.len(),
            };
            let mut all = Vec::new();
            // The frame before does not matter: the edge can have come there in small steps.
            let read = Read {
                held: &held,
                now: &now,
                before: &now,
                reference: &reference,
            };
            read.edges_along(line, |_, _, _, _, jumped| all.push(jumped));
            assert!(all.iter().all(|&jumped| jumped == all[0]));
            all[0]
        };
        // The light stripe gave 49 of its 100 code values to the dark one, then 50.
        assert!(!jumped([0, 0, 0, 49, 100, 100, 100, 100]));
        assert!(jumped([0, 0, 0, 50, 100, 100, 100, 100]));
        assert!(jumped([0, 0, 0, 0, 50, 100, 100, 100]));
    }

    #[test]
    fn the_edges_of_a_tile_jumped_when_a_quarter_of_them_did() {
        let edges = |jumped: i64| Edges {
            contrast: 400,
            jumped,
            ..Edges::default()
        };
        assert!(!edges(99).jumped());
        assert!(edges(100).jumped());
        assert!(!Edges::default().jumped());
    }

    /// The edges of a row of `held` polarities with the code values `now` and `before`, as
    /// `(pixel, rising, moved, share)`.
    fn edges(held: &[u8], now: &[u16], before: &[u16]) -> Vec<(usize, bool, i64, i64)> {
        let mut found = Vec::new();
        let line = Line {
            first: 0,
            stride: 1,
            length: held.len(),
        };
        let read = Read {
            held,
            now,
            before,
            reference: before,
        };
        read.edges_along(line, |pixel, rising, moved, share, _| {
            found.push((pixel, rising, moved, share));
        });
        found
    }

    const DARK: u8 = HELD;
    const BRIGHT: u8 = HELD | LIGHT;

    #[test]
    fn the_window_of_an_edge_is_the_nearer_half_of_both_stripes() {
        // Four dark pixels, four light ones, five dark ones and one that is not held.
        let held = [
            DARK, DARK, DARK, DARK, BRIGHT, BRIGHT, BRIGHT, BRIGHT, DARK, DARK, DARK, DARK, DARK, 0,
        ];
        let now = [0, 0, 0, 0, 100, 100, 100, 100, 0, 0, 0, 0, 0, 0];
        let found = edges(&held, &now, &now);
        let windows: Vec<_> = found
            .iter()
            .map(|&(pixel, rising, ..)| (pixel, rising))
            .collect();
        assert_eq!(
            windows,
            [
                (2, true),
                (3, true),
                (4, true),
                (5, true),
                (6, false),
                (7, false),
                (8, false),
                (9, false),
            ]
        );
        // Each pixel has a quarter of the contrast of 100 code values, in 256 parts.
        assert!(
            found
                .iter()
                .all(|&(_, _, moved, share)| moved == 0 && share == 6_400)
        );
    }

    #[test]
    fn a_run_beside_a_pixel_that_is_not_held_has_no_edge_there() {
        let held = [DARK, DARK, 0, BRIGHT, BRIGHT];
        assert_eq!(edges(&held, &[0, 0, 0, 9, 9], &[0, 0, 0, 9, 9]), []);
    }

    /// The sums of the edges of one kind in the row.
    fn kind(held: &[u8], now: &[u16], before: &[u16], kind: bool) -> Edges {
        let mut sum = Edges::default();
        for (_, rising, moved, contrast) in edges(held, now, before) {
            if rising == kind {
                sum.add(&Edges::of_pixel(moved, contrast, false));
            }
        }
        sum
    }

    #[test]
    fn code_values_that_pass_to_the_darker_side_move_an_edge_forward() {
        let held = [
            DARK, DARK, DARK, DARK, BRIGHT, BRIGHT, BRIGHT, BRIGHT, DARK, DARK, DARK, DARK,
        ];
        let before = [0, 0, 0, 0, 100, 100, 100, 100, 0, 0, 0, 0];
        // Both edges half a sample further along the row.
        let now = [0, 0, 0, 0, 50, 100, 100, 100, 50, 0, 0, 0];
        assert_eq!(kind(&held, &now, &before, true).step(), Some(SAMPLE / 2));
        assert_eq!(kind(&held, &now, &before, false).step(), Some(SAMPLE / 2));
        // The light stripe half a sample wider at both ends.
        let now = [0, 0, 0, 50, 100, 100, 100, 100, 50, 0, 0, 0];
        assert_eq!(kind(&held, &now, &before, true).step(), Some(-SAMPLE / 2));
        assert_eq!(kind(&held, &now, &before, false).step(), Some(SAMPLE / 2));
        // The samples beside the rising edge change and add up to the same.
        let now = [0, 0, 0, 30, 70, 100, 100, 100, 0, 0, 0, 0];
        assert_eq!(kind(&held, &now, &before, true).step(), Some(0));
    }

    /// What the stage shows of the middle tile of a frame of 80 by 80 pixels in tiles of 8,
    /// after the frames whose rows `row` gives per frame number: upright stripes four pixels
    /// wide, mapped where `mapped`.
    fn middle_tile(
        frames: u32,
        row: impl Fn(u32, usize) -> u16,
        mapped: impl Fn(u32) -> bool,
    ) -> Still {
        middle_tile_with(frames, row, mapped, 20 << 16)
    }

    /// [`middle_tile`] with a least change of the critical difference of `least_change`.
    fn middle_tile_with(
        frames: u32,
        row: impl Fn(u32, usize) -> u16,
        mapped: impl Fn(u32) -> bool,
        least_change: i64,
    ) -> Still {
        let (stage, tile) = stage_after(frames, row, mapped, least_change);
        stage.still()[tile]
    }

    /// The stage after the frames of [`middle_tile_with`], and the middle tile.
    fn stage_after(
        frames: u32,
        row: impl Fn(u32, usize) -> u16,
        mapped: impl Fn(u32) -> bool,
        least_change: i64,
    ) -> (Stillness, usize) {
        const SIDE: usize = 80;
        let tiles = Tiles::new(8, SIDE, SIDE);
        let mut stage = Stillness::new(tiles, SIDE, SIDE * SIDE, grey());
        let bands = Bands::new(SIDE);
        let mut last = vec![0; SIDE * SIDE];
        for number in 1..=frames {
            let map: Vec<MapPixel> = (0..SIDE * SIDE)
                .map(|pixel| {
                    let column = pixel % SIDE;
                    if mapped(number) {
                        let along = u8::try_from(column % 4).expect("0 to 3");
                        MapPixel::on_stripe(column % 8 < 4, along, 3 - along)
                    } else {
                        MapPixel::default()
                    }
                })
                .collect();
            let luminance: Vec<u32> = (0..SIDE * SIDE)
                .map(|pixel| {
                    let code = u32::from(row(number, pixel % SIDE));
                    code * code * 200
                })
                .collect();
            for (last, map) in last.iter_mut().zip(&map) {
                if map.pairs != 0 {
                    *last = number;
                }
            }
            stage.observe(
                Observed {
                    number,
                    map: &map,
                    last: &last,
                    gap_from: number.saturating_sub(15).max(1),
                    memory_from: number.saturating_sub(30).max(1),
                    luminance: &luminance,
                    least_change,
                },
                &bands,
            );
        }
        (stage, tiles.of(SIDE / 2, SIDE / 2))
    }

    /// Light stripes of 200 on columns 0 to 3 of every eight, dark ones of 40.
    fn stripes(column: usize) -> u16 {
        if column % 8 < 4 { 200 } else { 40 }
    }

    const UNCHANGED: Still = Still {
        in_place: true,
        unchanged: true,
    };

    #[test]
    fn the_surroundings_speak_from_64_tiles_with_edges_of_each_kind() {
        // 9 by 9 tiles of 8 pixels with stripes 2 pixels wide, so that every tile holds rising
        // and falling edges of its own. The frame map holds the first `mapped` tiles.
        const SIDE: usize = 72;
        let in_place = |mapped: usize| {
            let tiles = Tiles::new(8, SIDE, SIDE);
            let mut stage = Stillness::new(tiles, SIDE, SIDE * SIDE, grey());
            let bands = Bands::new(SIDE);
            let map: Vec<MapPixel> = (0..SIDE * SIDE)
                .map(|pixel| {
                    let (column, row) = (pixel % SIDE, pixel / SIDE);
                    if tiles.of(column, row) < mapped {
                        let along = u8::try_from(column % 2).expect("0 or 1");
                        MapPixel::on_stripe(column % 4 < 2, along, 1 - along)
                    } else {
                        MapPixel::default()
                    }
                })
                .collect();
            let luminance: Vec<u32> = (0..SIDE * SIDE)
                .map(|pixel| {
                    if pixel % SIDE % 4 < 2 {
                        8_000_000
                    } else {
                        320_000
                    }
                })
                .collect();
            let last: Vec<u32> = map.iter().map(|map| u32::from(map.pairs != 0)).collect();
            for number in 1..=3 {
                let last: Vec<u32> = last.iter().map(|&shown| shown * number).collect();
                stage.observe(
                    Observed {
                        number,
                        map: &map,
                        last: &last,
                        gap_from: 1,
                        memory_from: 1,
                        luminance: &luminance,
                        least_change: 20 << 16,
                    },
                    &bands,
                );
            }
            stage.still()[tiles.of(SIDE / 2, SIDE / 2)].in_place
        };
        assert!(in_place(64));
        assert!(!in_place(63));
    }

    #[test]
    fn the_axis_changes_when_the_other_one_is_crossed_more_than_twice_as_often() {
        let crossed = |rows: i64, columns: i64| {
            let mut around = Sums::default();
            around.edges[0][0].contrast = rows;
            around.edges[1][0].contrast = columns;
            around
        };
        // With no axis before, the one crossed more often; rows on a tie.
        assert_eq!(axis(&crossed(5, 5), NO_AXIS), 0);
        assert_eq!(axis(&crossed(5, 6), NO_AXIS), 1);
        // From rows to columns, and back, only past twice as much.
        assert_eq!(axis(&crossed(5, 10), 0), 0);
        assert_eq!(axis(&crossed(5, 11), 0), 1);
        assert_eq!(axis(&crossed(10, 5), 1), 1);
        assert_eq!(axis(&crossed(11, 5), 1), 0);
    }

    #[test]
    fn stripes_that_stay_are_unchanged() {
        assert_eq!(
            middle_tile(40, |_, column| stripes(column), |_| true),
            UNCHANGED
        );
    }

    #[test]
    fn stripes_whose_samples_beside_an_edge_trade_code_values_are_unchanged() {
        // In every other frame the first sample of each light stripe gives 30 code values to
        // the second.
        let row = |frame: u32, column: usize| match (frame % 2, column % 8) {
            (1, 0) => 170,
            (1, 1) => 230,
            _ => stripes(column),
        };
        assert_eq!(middle_tile(40, row, |_| true), UNCHANGED);
    }

    #[test]
    fn stripes_that_move_an_eighth_of_a_sample_are_not_in_place() {
        // From frame 20 on the picture lies an eighth of a sample further along the rows.
        let row = |frame: u32, column: usize| {
            let moved = (7 * stripes(column) + stripes(column + 7)) / 8;
            if frame < 20 { stripes(column) } else { moved }
        };
        assert_eq!(middle_tile(19, row, |_| true), UNCHANGED);
        assert_eq!(middle_tile(20, row, |_| true), Still::default());
        // A second later the move has left the turn memory.
        assert_eq!(middle_tile(50, row, |_| true), Still::default());
        assert_eq!(middle_tile(52, row, |_| true), UNCHANGED);
    }

    #[test]
    fn a_jump_at_the_frame_that_renews_the_reference_shows() {
        // The reference is frame 1, which has left the turn memory at frame 32. From that frame
        // on the picture lies a sample further along the rows.
        let row = |frame: u32, column: usize| stripes(column + usize::from(frame >= 32));
        let kinds = |frames: u32| {
            let (stage, tile) = stage_after(frames, row, |_| true, 20 << 16);
            let newest = stage.frames.back().expect("a frame was kept");
            core::array::from_fn::<_, KINDS, _>(|kind| newest.tiles[tile].known[kind])
        };
        assert_eq!(kinds(31), [Known::Value; KINDS]);
        assert_eq!(kinds(32), [Known::Jumped; KINDS]);
        // Frame 32 is the reference from then on.
        assert_eq!(kinds(33), [Known::Value; KINDS]);
    }

    #[test]
    fn stripes_that_grow_wider_in_place_are_not_in_place() {
        // The light stripes take half a sample from the dark ones on both sides: 80 of the 160
        // code values between the stripes. The two kinds of edge move opposite ways, so their
        // mean stays, and each kind is held to half a sample on its own.
        let widened = |to: u16| {
            move |frame: u32, column: usize| match (frame < 20, column % 8) {
                (false, 4 | 7) => to,
                _ => stripes(column),
            }
        };
        assert_eq!(middle_tile(20, widened(120), |_| true), Still::default());
        assert!(middle_tile(20, widened(119), |_| true).in_place);
    }

    #[test]
    fn stripes_that_move_a_sixteenth_of_a_sample_are_not_in_place() {
        // The first sample of every light stripe gives code values up and the first of every
        // dark one takes them: both kinds of edge move on by that share of the 160 code values
        // between the stripes. Ten are a sixteenth of a sample.
        let moved = |by: u16| {
            move |frame: u32, column: usize| match (frame < 20, column % 8) {
                (false, 0) => 200 - by,
                (false, 4) => 40 + by,
                _ => stripes(column),
            }
        };
        assert!(middle_tile(20, moved(9), |_| true).in_place);
        assert_eq!(middle_tile(20, moved(10), |_| true), Still::default());
    }

    #[test]
    fn stripes_that_dim_by_the_critical_difference_are_in_place_and_changed() {
        // Light stripes of 200 are 8,000,000 units; 190 code values are 7,220,000, less by
        // under 20 cd/m2, and 180 are 6,480,000, less by more.
        let dimmed = |to: u16| {
            move |frame: u32, column: usize| match (frame < 20, column % 8) {
                (false, 0..=3) => to,
                _ => stripes(column),
            }
        };
        assert_eq!(middle_tile(20, dimmed(190), |_| true), UNCHANGED);
        let changed = Still {
            in_place: true,
            unchanged: false,
        };
        assert_eq!(middle_tile(20, dimmed(180), |_| true), changed);
        // At the limit: a change of exactly the least change is a change.
        let at = |least_change| middle_tile_with(20, dimmed(190), |_| true, least_change);
        assert_eq!(at(780_000), changed);
        assert_eq!(at(780_001), UNCHANGED);
    }

    #[test]
    fn stripes_the_frame_map_loses_for_a_frame_stay_held() {
        // From frame 20 on the picture lies an eighth of a sample further along the rows. The
        // frame map misses frame 20, and the held pixels still see the move.
        let row = |frame: u32, column: usize| {
            let moved = (7 * stripes(column) + stripes(column + 7)) / 8;
            if frame < 20 { stripes(column) } else { moved }
        };
        assert_eq!(middle_tile(22, row, |frame| frame != 20), Still::default());
        // Away for 20 frames, longer than the gap of 15, the stripes are a new pattern that has
        // not moved, although frame 20 is still inside the turn memory.
        let away = |frame| !(20..40).contains(&frame);
        assert_eq!(middle_tile(45, row, away), UNCHANGED);
    }

    #[test]
    fn grey_codes_fast_bucket_matches_partition_point() {
        use crate::colour::{Primaries, Range};
        use crate::frame::BitDepth;
        use crate::photometry::{Photometer, PhotometricModel};

        for bits in [8_u8, 10] {
            let depth = BitDepth::new(bits).expect("valid depth");
            for model in [
                PhotometricModel::Srgb,
                PhotometricModel::Bt1886,
                PhotometricModel::OfcomTable,
                PhotometricModel::Gamma22,
                PhotometricModel::Pq,
            ] {
                for range in [Range::Narrow, Range::Full] {
                    let photometer = Photometer::new(model, depth, range, Primaries::Bt709);
                    let levels = photometer.table().to_vec();
                    let grey = GreyCodes::new(levels.clone());
                    let top = levels.iter().copied().max().unwrap_or(0);
                    let brightest = u16::try_from(levels.partition_point(|&l| l < top)).unwrap();
                    let mut probes = vec![
                        0_u32,
                        1,
                        top.saturating_sub(1),
                        top,
                        top.saturating_add(1),
                        u32::MAX,
                    ];
                    for &level in &levels {
                        probes.push(level.saturating_sub(1));
                        probes.push(level);
                        probes.push(level.saturating_add(1));
                    }
                    for lum in probes {
                        let expected =
                            u16::try_from(levels.partition_point(|&l| l <= lum).saturating_sub(1))
                                .unwrap()
                                .min(brightest);
                        assert_eq!(
                            grey.code(lum),
                            expected,
                            "{bits}-bit {model:?} {range:?} lum={lum}"
                        );
                    }
                }
            }
        }
    }
}
