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

#[cfg(target_arch = "x86_64")]
mod edges;
#[cfg(target_arch = "x86_64")]
mod hold;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

use super::frame_map::{MapPixel, TileRole, Tiles};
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

/// Maximum window length covered by the exact compile-time reciprocal table [`SHARE_RECIP`].
const SHARE_RECIP_MAX: usize = 256;

/// Fixed-point shift for [`SHARE_RECIP`]. Since `|contrast| <= u16::MAX` and `SHARES = 256`,
/// `mag = |contrast| * SHARES < 2^24`, so `mag * (d - 1) < 2^32 < 2^36` and `mag * M < 2^60 < 2^64`.
const SHARE_RECIP_SHIFT: u32 = 36;

const fn build_share_recip() -> [u64; SHARE_RECIP_MAX + 1] {
    let mut table = [0_u64; SHARE_RECIP_MAX + 1];
    let one = 1_u64 << SHARE_RECIP_SHIFT;
    let mut d = 1_usize;
    while d <= SHARE_RECIP_MAX {
        table[d] = one.div_ceil(d as u64);
        d += 1;
    }
    table
}

/// Exact unsigned reciprocal multipliers `ceil(2^36 / d)` for `d in 1..=256`.
const SHARE_RECIP: [u64; SHARE_RECIP_MAX + 1] = build_share_recip();

/// Exact truncated-toward-zero division `contrast * SHARES / len`.
#[inline]
fn div_share(contrast: i64, len: usize) -> i64 {
    let abs = contrast.unsigned_abs();
    if len > 0 && len <= SHARE_RECIP_MAX && u16::try_from(abs).is_ok() {
        let mag = abs * (SHARES.cast_unsigned());
        let q = ((mag * SHARE_RECIP[len]) >> SHARE_RECIP_SHIFT).cast_signed();
        if contrast < 0 { -q } else { q }
    } else {
        contrast * SHARES / i64::try_from(len).expect("a window")
    }
}

/// A step of a place is at most this, 256 samples. The sum of the steps of a series saturates.
const LARGEST_STEP: i64 = 1 << 24;

/// The edges of one kind in a tile jumped when the windows of at least one in this many of them,
/// by contrast, each show their edge half a sample or more from where it lay at the reference
/// frame. Lines that move opposite ways cancel in the sum of a tile. In the stationary encodes
/// of issue 205 no tile inside the pattern reaches one in 16.
const JUMPED_EDGES: i64 = 4;

const HELD: u8 = 1;
const LIGHT: u8 = 2;

/// Maximum number of recycled grey-code planes kept per [`GreyCodePool`].
const GREY_CODE_POOL_MAX: usize = 12;

/// Thread-safe reusable buffer pool for precomputed [`GreyCodePlane`]s across replay batches.
#[derive(Debug, Default)]
pub(crate) struct GreyCodePool {
    u8_bufs: Mutex<Vec<Vec<u8>>>,
    u16_bufs: Mutex<Vec<Vec<u16>>>,
}

impl GreyCodePool {
    /// Checks out a reusable grey-code buffer of `pixels` elements (`u8` for SDR, `u16` for HDR).
    pub(crate) fn take_buf(&self, is_u8: bool, pixels: usize) -> GreyCodeBuf {
        if is_u8 {
            let mut buf = self
                .u8_bufs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop()
                .unwrap_or_default();
            if buf.len() != pixels {
                buf.resize(pixels, 0);
            }
            GreyCodeBuf::U8(buf)
        } else {
            let mut buf = self
                .u16_bufs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop()
                .unwrap_or_default();
            if buf.len() != pixels {
                buf.resize(pixels, 0);
            }
            GreyCodeBuf::U16(buf)
        }
    }

    /// Freezes a filled [`GreyCodeBuf`] into a shared [`Arc<GreyCodePlane>`] whose backing
    /// allocation automatically returns to `self` when the final `Arc` reference drops.
    pub(crate) fn freeze(self: &Arc<Self>, data: GreyCodeBuf) -> Arc<GreyCodePlane> {
        Arc::new(GreyCodePlane {
            data,
            pool: Some(Arc::downgrade(self)),
        })
    }

    /// Caps stored spare grey-code buffers to `max_spares` per element width.
    pub(crate) fn trim(&self, max_spares: usize) {
        let mut u8_guard = self
            .u8_bufs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if u8_guard.len() > max_spares {
            u8_guard.truncate(max_spares);
            u8_guard.shrink_to_fit();
        }
        drop(u8_guard);
        let mut u16_guard = self
            .u16_bufs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if u16_guard.len() > max_spares {
            u16_guard.truncate(max_spares);
            u16_guard.shrink_to_fit();
        }
    }
}

/// Writable backing buffer for one frame's precomputed grey codes before freezing into
/// [`GreyCodePlane`].
#[derive(Debug)]
pub(crate) enum GreyCodeBuf {
    /// Compact 8-bit grey codes when `GreyCodes::is_u8()` holds (`brightest <= 255`).
    U8(Vec<u8>),
    /// Full 16-bit grey codes for HDR / high-bit-depth models (`brightest > 255`).
    U16(Vec<u16>),
}

/// Immutable shared grey-code plane produced once per photometry in Phase 1 and shared across all
/// detectors using that photometry in Phase 2 via `O(1)` `Arc::clone`.
#[derive(Debug)]
pub(crate) struct GreyCodePlane {
    data: GreyCodeBuf,
    pool: Option<Weak<GreyCodePool>>,
}

impl GreyCodePlane {
    #[cfg(test)]
    pub(crate) fn as_u8(&self) -> Option<&[u8]> {
        match &self.data {
            GreyCodeBuf::U8(v) => Some(v.as_slice()),
            GreyCodeBuf::U16(_) => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn as_u16(&self) -> Option<&[u16]> {
        match &self.data {
            GreyCodeBuf::U16(v) => Some(v.as_slice()),
            GreyCodeBuf::U8(_) => None,
        }
    }
}

impl Drop for GreyCodePlane {
    fn drop(&mut self) {
        let Some(pool) = self.pool.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        match &mut self.data {
            GreyCodeBuf::U8(buf) if !buf.is_empty() => {
                let mut guard = pool
                    .u8_bufs
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if guard.len() < GREY_CODE_POOL_MAX {
                    guard.push(core::mem::take(buf));
                }
            }
            GreyCodeBuf::U16(buf) if !buf.is_empty() => {
                let mut guard = pool
                    .u16_bufs
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if guard.len() < GREY_CODE_POOL_MAX {
                    guard.push(core::mem::take(buf));
                }
            }
            _ => {}
        }
    }
}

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

/// A luminance has at most this many bits of bucket, 16,384 buckets (32 KiB fast table for
/// 12-bit/HDR, 16–32 KiB L1D-friendly on SDR), eliminating `SLOW_BUCKET` binary searches on SDR.
const BUCKET_BITS: u32 = 14;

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

    /// Whether every possible grey code fits losslessly in `u8` (`brightest <= 255`).
    #[inline]
    pub(crate) const fn is_u8(&self) -> bool {
        self.brightest <= u8::MAX as u16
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
        self.code_slow(bucket, luminance)
    }

    #[inline(never)]
    fn code_slow(&self, bucket: usize, luminance: u32) -> u16 {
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

    /// Converts one band of `luma` (whose minimum is `lo` and maximum is `hi`) into `dst[range]`.
    pub(crate) fn convert_band(
        &self,
        luma: &[u32],
        lo: u32,
        hi: u32,
        dst: &mut GreyCodeBuf,
        range: core::ops::Range<usize>,
    ) {
        match dst {
            GreyCodeBuf::U8(buf) => self.convert_slice_u8(luma, lo, hi, &mut buf[range]),
            GreyCodeBuf::U16(buf) => self.convert_slice_u16(luma, lo, hi, &mut buf[range]),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "GreyCodeBuf::U8 is only constructed when is_u8() (brightest <= 255)"
    )]
    fn convert_slice_u8(&self, luma: &[u32], lo: u32, hi: u32, dst: &mut [u8]) {
        debug_assert!(self.is_u8());
        debug_assert_eq!(luma.len(), dst.len());
        if luma.is_empty() {
            return;
        }
        if lo == hi {
            dst.fill(self.code(lo) as u8);
            return;
        }
        let shift = self.shift;
        let fast = self.fast.as_slice();
        let brightest = self.brightest as u8;
        let lo_b = usize::try_from(lo >> shift).expect("a bucket");
        if lo_b >= fast.len() {
            dst.fill(brightest);
            return;
        }
        let hi_b = usize::try_from(hi >> shift).expect("a bucket");
        if lo_b == hi_b {
            let entry = fast[lo_b];
            if entry < SLOW_BUCKET {
                dst.fill(entry as u8);
                return;
            }
        }
        for (out, &v) in dst.iter_mut().zip(luma) {
            let bucket = usize::try_from(v >> shift).expect("a bucket");
            *out = match fast.get(bucket) {
                Some(&entry) if entry < SLOW_BUCKET => entry as u8,
                Some(_) => self.code_slow(bucket, v) as u8,
                None => brightest,
            };
        }
    }

    fn convert_slice_u16(&self, luma: &[u32], lo: u32, hi: u32, dst: &mut [u16]) {
        debug_assert_eq!(luma.len(), dst.len());
        if luma.is_empty() {
            return;
        }
        if lo == hi {
            dst.fill(self.code(lo));
            return;
        }
        let shift = self.shift;
        let fast = self.fast.as_slice();
        let brightest = self.brightest;
        let lo_b = usize::try_from(lo >> shift).expect("a bucket");
        if lo_b >= fast.len() {
            dst.fill(brightest);
            return;
        }
        let hi_b = usize::try_from(hi >> shift).expect("a bucket");
        if lo_b == hi_b {
            let entry = fast[lo_b];
            if entry < SLOW_BUCKET {
                dst.fill(entry);
                return;
            }
        }
        for (out, &v) in dst.iter_mut().zip(luma) {
            let bucket = usize::try_from(v >> shift).expect("a bucket");
            *out = match fast.get(bucket) {
                Some(&entry) if entry < SLOW_BUCKET => entry,
                Some(_) => self.code_slow(bucket, v),
                None => brightest,
            };
        }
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
    #[inline]
    fn step(&self) -> Option<i64> {
        if self.contrast <= 0 {
            return None;
        }
        if self.moved == 0 {
            return Some(0);
        }
        if self.moved >= self.contrast {
            return Some(LARGEST_STEP);
        }
        if self.moved <= -self.contrast {
            return Some(-LARGEST_STEP);
        }
        if let Some(num) = self.moved.checked_mul(SHARES * SAMPLE) {
            return Some(num / self.contrast);
        }
        let step = i128::from(self.moved) * i128::from(SHARES * SAMPLE) / i128::from(self.contrast);
        Some(
            i64::try_from(step.clamp(i128::from(-LARGEST_STEP), i128::from(LARGEST_STEP)))
                .expect("clamped"),
        )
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
    #[inline]
    fn step(&self) -> Option<i64> {
        let [dark, light] = self.stripes;
        (dark.pixels > 0 && light.pixels > 0).then(|| {
            let light_avg = if light.changed == 0 {
                0
            } else {
                light.changed / i64::from(light.pixels)
            };
            let dark_avg = if dark.changed == 0 {
                0
            } else {
                dark.changed / i64::from(dark.pixels)
            };
            light_avg - dark_avg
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

/// Alternate initial-axis trajectory for a single tile that hit the 2x `axis()` hysteresis tie
/// band on the first `Full` frame (`k0`) after far-history elision.
#[derive(Clone, Debug)]
struct AltTileTrace {
    tile: usize,
    /// `(frame_number, entry)` for the alternate initial axis hypothesis (`1 - primary_axis`)
    /// starting at `k0`.
    entries: VecDeque<(u32, Entry)>,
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
struct Read<'a, C = u16> {
    held: &'a [u8],
    now: &'a [C],
    before: &'a [C],
    reference: &'a [C],
}

/// A code value as the planes hold it.
trait Code: Copy + Default + PartialEq + Into<i64> + Into<u16> + Send + Sync + 'static {
    /// The planes, if they hold bytes.
    fn bytes(read: Read<'_, Self>) -> Option<Read<'_, u8>>;
}

impl Code for u8 {
    fn bytes(read: Read<'_, Self>) -> Option<Read<'_, u8>> {
        Some(read)
    }
}

impl Code for u16 {
    fn bytes(_: Read<'_, Self>) -> Option<Read<'_, u8>> {
        None
    }
}

impl<C: Copy + Into<i64>> Read<'_, C> {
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
                let rise = self.now[last_pixel].into() - self.now[first_pixel].into();
                let contrast = if rising { rise } else { -rise };
                let share = div_share(contrast, to - from);
                let mut since_reference = 0_i64;
                let mut p = first_pixel;
                for _ in from..to {
                    since_reference += self.now[p].into() - self.reference[p].into();
                    p += line.stride;
                }
                let jumped = contrast > 0 && SAMPLE * since_reference.abs() >= OWN_PLACE * contrast;
                if core::ptr::eq(self.now.as_ptr(), self.before.as_ptr()) {
                    for inside in from..to {
                        add(inside, rising, 0, share, jumped);
                    }
                } else {
                    let mut p = first_pixel;
                    for inside in from..to {
                        let change = self.now[p].into() - self.before[p].into();
                        let moved = if rising { -change } else { change };
                        add(inside, rising, moved, share, jumped);
                        p += line.stride;
                    }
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

/// Far-history stillness elision mode for `history_only` replay frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StillMode {
    /// Full stillness update (required from `k0` through the next queried frame, or non-replay).
    #[default]
    Full,
    /// Regime B (`hold_warmup <= num < k0`): update `held` polarity mask and `O(1)` luminance
    /// metadata so `held` is 100% bit-exact at `k0`, skipping grey-code conversion, `sum`,
    /// `sum_around`, `keep`, and `show`.
    HoldOnly,
    /// Regime A (`num < hold_warmup` or after the last queried frame): maintain `O(1)`
    /// `code_state` / `now_lum` / `before_lum` / `ref_lum` / `reference_at` metadata only,
    /// skipping `hold`, grey-code conversion, `sum`, `sum_around`, `keep`, and `show`.
    SkipAll,
}

#[inline]
fn tile_held(tile_any_held: &[u64], tile: usize) -> bool {
    ((tile_any_held[tile >> 6] >> (tile & 63)) & 1) != 0
}

/// Reusable worker buffers for gathering one tile-column of the four stillness planes.
struct ColumnBuffers<C> {
    held: Vec<u8>,
    now: Vec<C>,
    before: Vec<C>,
    reference: Vec<C>,
    active_rows: Vec<usize>,
}

impl<C> Default for ColumnBuffers<C> {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            now: Vec::new(),
            before: Vec::new(),
            reference: Vec::new(),
            active_rows: Vec::new(),
        }
    }
}

impl<C: Copy + Default> ColumnBuffers<C> {
    #[expect(
        clippy::too_many_arguments,
        reason = "source planes, tile geometry, column span, repeat flag and per-tile held bitset"
    )]
    fn gather(
        &mut self,
        read: Read<'_, C>,
        tiles: Tiles,
        width: usize,
        height: usize,
        tile_column: usize,
        col_start: usize,
        count: usize,
        before_equals_now: bool,
        tile_any_held: &[u64],
    ) -> Option<([bool; 128], usize)> {
        self.active_rows.clear();
        for ty in 0..tiles.rows {
            if tile_held(tile_any_held, ty * tiles.columns + tile_column) {
                self.active_rows.push(ty);
            }
        }
        if self.active_rows.is_empty() {
            return None;
        }
        let need = count * height;
        if self.held.len() < need {
            self.held.resize(need, 0);
            self.now.resize(need, C::default());
            self.reference.resize(need, C::default());
        }
        if !before_equals_now && self.before.len() < need {
            self.before.resize(need, C::default());
        }
        let held_slice = &mut self.held[..need];
        held_slice.fill(0);
        let now_slice = &mut self.now[..need];
        let ref_slice = &mut self.reference[..need];
        let mut col_has_held = [false; 128];
        let mut any_held = false;
        if before_equals_now {
            for &ty in &self.active_rows {
                let row_start = ty * tiles.side;
                let row_end = (row_start + tiles.side).min(height);
                for row in row_start..row_end {
                    let row_off = row * width + col_start;
                    let h_src = &read.held[row_off..row_off + count];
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
            }
        } else {
            let before_slice = &mut self.before[..need];
            for &ty in &self.active_rows {
                let row_start = ty * tiles.side;
                let row_end = (row_start + tiles.side).min(height);
                for row in row_start..row_end {
                    let row_off = row * width + col_start;
                    let h_src = &read.held[row_off..row_off + count];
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
        }
        any_held.then_some((col_has_held, need))
    }
}

/// Compact per-tile-column bitmask for vertical edges: stack-inline up to 256 tile-columns
/// (4096px wide at 16px tiles), with heap fallback for wider frames.
#[derive(Clone, Debug)]
enum ColVertMask {
    Inline([u64; 4]),
    Heap(Vec<u64>),
}

impl ColVertMask {
    fn new(words: usize) -> Self {
        if words <= 4 {
            Self::Inline([0; 4])
        } else {
            Self::Heap(vec![0; words])
        }
    }

    #[inline]
    fn as_slice(&self) -> &[u64] {
        match self {
            Self::Inline(arr) => arr,
            Self::Heap(v) => v,
        }
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [u64] {
        match self {
            Self::Inline(arr) => arr,
            Self::Heap(v) => v,
        }
    }

    #[inline]
    fn contains(&self, tc: usize) -> bool {
        ((self.as_slice()[tc >> 6] >> (tc & 63)) & 1) != 0
    }

    #[inline]
    fn insert(&mut self, tc: usize) {
        self.as_mut_slice()[tc >> 6] |= 1_u64 << (tc & 63);
    }

    fn or_into(&self, dst: &mut [u64]) {
        for (d, &s) in dst.iter_mut().zip(self.as_slice()) {
            *d |= s;
        }
    }
}

/// Per-band summary returned by [`Stillness::hold_update_band`].
#[derive(Debug)]
struct BandHoldResult {
    any: bool,
    changed: bool,
    hold_through: u32,
    band_chunks: u64,
    col_vert: ColVertMask,
    band_tiles: ColVertMask,
}

#[cfg(target_arch = "x86_64")]
impl BandHoldResult {
    /// A band without a held pixel, in a frame whose tile columns take `col_words` words.
    fn none(col_words: usize) -> Self {
        Self {
            any: false,
            changed: false,
            hold_through: u32::MAX,
            band_chunks: 0,
            col_vert: ColVertMask::new(col_words),
            band_tiles: ColVertMask::new(0),
        }
    }
}

/// Summary handed from [`Stillness::fused_presence_and_hold`] (Phase 2a) to
/// [`Stillness::finish_after_fused_hold`] (Phase 2b, overlapped with motion and plateau).
#[derive(Clone, Copy, Debug)]
pub(crate) struct FusedHoldOutcome {
    any_held: bool,
    expired: bool,
    codes_materialized: bool,
}

/// Whether the stripes around each tile kept their place and their contrast over the frames of
/// the turn memory.
#[expect(
    clippy::struct_excessive_bools,
    reason = "stillness caches independent history-only and far-history skip soundness flags"
)]
#[derive(Clone, Debug)]
pub(crate) struct Stillness {
    tiles: Tiles,
    width: usize,
    pixels: usize,
    grey: GreyCodes,
    /// Per pixel, [`HELD`] while it is a pattern pixel or was one a gap ago, with [`LIGHT`] when
    /// its stripe was light at its last showing.
    held: Vec<u8>,
    /// Per-tile-column bitmask of tile-columns whose vertically adjacent held pixels hold
    /// opposing non-zero polarities (`tiles.columns.div_ceil(64)` words).
    held_col_vertical_edges: Vec<u64>,
    /// The latest gap cutoff that preserves every held pixel absent from the map.
    hold_through: u32,
    /// The grey code values of the frame before and of the frame.
    before: Vec<u16>,
    now: Vec<u16>,
    /// State of `before`/`now` and the cached repeat-frame sums.
    code_state: CodeState,
    /// The code values of frame `reference_at`, the reference frame: the first frame with a
    /// held pixel after one with none, and then the first frame read after the reference has
    /// left the turn memory.
    reference: Vec<u16>,
    pub(crate) reference_at: u32,
    sums: Vec<Sums>,
    /// Tile indices with non-zero held sums on the latest [`Self::sum`] pass.
    active_tiles: Vec<usize>,
    /// Per tile-row flag indicating whether at least one tile in the row is active.
    active_rows: Vec<bool>,
    /// Inclusive `(min_row, max_row)` and `(min_col, max_col)` bounds of `active_tiles`.
    active_row_bounds: (usize, usize),
    active_col_bounds: (usize, usize),
    /// Horizontal sliding-window scratch for [`Self::sum_around`].
    horiz_around: Vec<Around>,
    /// Reusable vertical sliding-window column accumulator for [`Self::sum_around`].
    col_acc: Vec<Around>,
    around: Vec<Around>,
    /// Precomputed tile index per column and tile row per row.
    col_tile: Vec<usize>,
    row_tile: Vec<usize>,
    /// The frames of the turn memory and the one before it, oldest first.
    frames: VecDeque<Kept>,
    /// Sparse alternate initial-axis traces for tiles that fell in the 2x `axis()` hysteresis tie
    /// band at `k0` after far-history elision; verified against `within` on queried frames.
    alt_traces: Vec<AltTileTrace>,
    /// The luminance floor used to classify the retained readings.
    last_floor: Option<i64>,
    pub(crate) history_only: bool,
    /// Far-history elision mode for the next observation (only active when `history_only` is true).
    pub(crate) skip_mode: StillMode,
    /// True after at least one non-empty frame was elided via `SkipAll` or `HoldOnly` since the
    /// last `reset_empty`, so the first subsequent `Full` `keep()` seeds `alt_traces` for any
    /// tiles in the 2x `axis()` tie band.
    skipped_frames: bool,
    /// True when `self.held` was skipped during `SkipAll` and must be zeroed once before `hold()`.
    held_stale: bool,
    /// Set to `true` if far-history elision cannot prove queried `still` invariance across
    /// `alt_traces` (or re-entered `Full` with stale `held`), requesting a safe non-skipping retry.
    skip_ambiguous: bool,
    /// The entries of frames that left the memory, for reuse.
    spare: Vec<Vec<Entry>>,
    /// Per tile and series, whether it stayed within its floor: scratch of [`Self::show`].
    within: Vec<[bool; SERIES]>,
    still: Vec<Still>,
    /// Reusable per-band row-sum scratch buffers kept across frames.
    row_parts: Vec<(usize, Vec<Sums>)>,
    /// Reusable per-tile-column vertical-edge scratch buffers kept across frames.
    col_parts: Vec<Vec<[Edges; KINDS]>>,
    /// Per-band bitmask of bands that currently contain at least one held pixel (`num_bands <= 128`).
    band_any_held: [u64; 2],
    /// Per-tile bitset indicating tiles that currently contain at least one held pixel
    /// (`tiles.count().div_ceil(64)` words, ~1 KiB at 1080p).
    tile_any_held: Vec<u64>,
    /// Horizontal chunk width (`width.div_ceil(64).max(1)`) and chunk count (`<= 64`) per band
    /// for fine-grained lazy grey-code materialization.
    chunk_width: usize,
    num_chunks: usize,
    /// Per-band 64-chunk bitmask of chunks that currently contain at least one held pixel.
    band_held_chunks: Vec<u64>,
    /// Optional shared precomputed grey-code planes (`u8` for SDR, `u16` for HDR) produced in P1.
    now_codes: Option<Arc<GreyCodePlane>>,
    before_codes: Option<Arc<GreyCodePlane>>,
    ref_codes: Option<Arc<GreyCodePlane>>,
    /// Optional zero-copy luminance arcs for lazy held-chunk grey-code materialization.
    now_lum: Option<Arc<Vec<u32>>>,
    before_lum: Option<Arc<Vec<u32>>>,
    ref_lum: Option<Arc<Vec<u32>>>,
    gen_counter: u64,
    now_gen: u64,
    before_gen: u64,
    ref_gen: u64,
    now_chunk_gen: Vec<u64>,
    before_chunk_gen: Vec<u64>,
    ref_chunk_gen: Vec<u64>,
}

impl Stillness {
    /// Releases all Pass-1 pixel/tile buffers once Pass 1 has ended and no further scans will run.
    pub(crate) fn release_pass1_buffers(&mut self) {
        self.held = Vec::new();
        self.held_col_vertical_edges = Vec::new();
        self.before = Vec::new();
        self.now = Vec::new();
        self.reference = Vec::new();
        self.sums = Vec::new();
        self.active_tiles = Vec::new();
        self.active_rows = Vec::new();
        self.horiz_around = Vec::new();
        self.col_acc = Vec::new();
        self.around = Vec::new();
        self.col_tile = Vec::new();
        self.row_tile = Vec::new();
        self.frames = VecDeque::new();
        self.alt_traces = Vec::new();
        self.spare = Vec::new();
        self.within = Vec::new();
        self.still = Vec::new();
        self.row_parts = Vec::new();
        self.col_parts = Vec::new();
        self.band_held_chunks = Vec::new();
        self.tile_any_held = Vec::new();
        self.now_codes = None;
        self.before_codes = None;
        self.ref_codes = None;
        self.now_lum = None;
        self.before_lum = None;
        self.ref_lum = None;
        self.now_chunk_gen = Vec::new();
        self.before_chunk_gen = Vec::new();
        self.ref_chunk_gen = Vec::new();
    }

    /// The stage for frames of `pixels` pixels in rows of `width`, with the tiles `tiles` and
    /// the grey codes of the detector's photometric model.
    ///
    /// Heavy per-pixel and per-tile scratch planes stay unallocated until the first detailed
    /// observation, so Pass-1 bounds-only detectors and motion-synced peer detectors hold no
    /// unused stillness buffers.
    pub(crate) fn new(tiles: Tiles, width: usize, pixels: usize, grey: GreyCodes) -> Self {
        let chunk_width = width.div_ceil(64).max(1);
        let num_chunks = width.div_ceil(chunk_width);
        Self {
            tiles,
            width,
            pixels,
            grey,
            held: Vec::new(),
            held_col_vertical_edges: Vec::new(),
            hold_through: 0,
            before: Vec::new(),
            now: Vec::new(),
            code_state: CodeState::Empty,
            reference: Vec::new(),
            reference_at: 0,
            sums: Vec::new(),
            active_tiles: Vec::new(),
            active_rows: Vec::new(),
            active_row_bounds: (0, 0),
            active_col_bounds: (0, 0),
            horiz_around: Vec::new(),
            col_acc: Vec::new(),
            around: Vec::new(),
            col_tile: Vec::new(),
            row_tile: Vec::new(),
            frames: VecDeque::new(),
            alt_traces: Vec::new(),
            last_floor: None,
            history_only: false,
            skip_mode: StillMode::Full,
            skipped_frames: false,
            held_stale: false,
            skip_ambiguous: false,
            spare: Vec::new(),
            within: Vec::new(),
            still: vec![Still::default(); tiles.count()],
            row_parts: Vec::new(),
            col_parts: Vec::new(),
            band_any_held: [0; 2],
            tile_any_held: Vec::new(),
            chunk_width,
            num_chunks,
            band_held_chunks: Vec::new(),
            now_codes: None,
            before_codes: None,
            ref_codes: None,
            now_lum: None,
            before_lum: None,
            ref_lum: None,
            gen_counter: 0,
            now_gen: 0,
            before_gen: 0,
            ref_gen: 0,
            now_chunk_gen: Vec::new(),
            before_chunk_gen: Vec::new(),
            ref_chunk_gen: Vec::new(),
        }
    }

    /// Allocates per-pixel and per-tile stillness working buffers lazily on the first detailed
    /// observation.
    fn ensure_allocated(&mut self) {
        if self.held.len() == self.pixels || self.pixels == 0 {
            return;
        }
        let pixels = self.pixels;
        let width = self.width;
        let height = pixels / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        let col_words = self.tiles.columns.div_ceil(64);
        let tile_count = self.tiles.count();
        let total_chunks = num_bands * self.num_chunks;
        self.held = vec![0; pixels];
        self.held_col_vertical_edges = vec![0; col_words];
        self.sums = vec![Sums::default(); tile_count];
        self.active_rows = vec![false; self.tiles.rows];
        self.horiz_around = vec![Around::default(); tile_count];
        self.col_acc = vec![Around::default(); self.tiles.columns];
        self.around = vec![Around::default(); tile_count];
        self.col_tile = (0..width).map(|c| c / self.tiles.side).collect();
        self.row_tile = (0..height).map(|r| r / self.tiles.side).collect();
        self.within = vec![[false; SERIES]; tile_count];
        if self.still.len() != tile_count {
            self.still = vec![Still::default(); tile_count];
        }
        self.tile_any_held = vec![0; tile_count.div_ceil(64)];
        self.band_held_chunks = vec![0; num_bands];
        self.now_chunk_gen = vec![0; total_chunks];
        self.before_chunk_gen = vec![0; total_chunks];
        self.ref_chunk_gen = vec![0; total_chunks];
    }

    /// Whether no pixel is currently held (`CodeState::Empty`).
    pub(crate) const fn is_empty(&self) -> bool {
        !self.code_state.has_codes()
    }

    /// Whether far-history elision encountered a 2x `axis()` tie-band ambiguity on re-entry.
    pub(crate) const fn skip_ambiguous(&self) -> bool {
        self.skip_ambiguous
    }

    /// What the stage shows of every tile at the frame observed last.
    pub(crate) fn still(&self) -> &[Still] {
        &self.still
    }

    /// Observes `frame` on the threads of `bands`. The sums are of whole numbers and add up the
    /// same in any order, so the result is the same on any number of threads.
    #[cfg(test)]
    pub(crate) fn observe(&mut self, frame: Observed<'_>, bands: &Bands) {
        self.observe_with_repeat(frame, false, None, None, None, bands);
    }

    /// Lazily allocates fallback `u16` grey-code planes when shared `Arc<GreyCodePlane>` is not
    /// provided (e.g. non-batch Pass-1 scans or unit tests).
    fn ensure_u16_planes(&mut self) {
        let pixels = self.held.len();
        if self.now.len() != pixels {
            self.now.resize(pixels, 0);
        }
        if self.before.len() != pixels {
            self.before.resize(pixels, 0);
        }
        if self.reference.len() != pixels {
            self.reference.resize(pixels, 0);
        }
    }

    fn copy_plane_to_u16(src: &GreyCodePlane, dst: &mut [u16]) {
        match &src.data {
            GreyCodeBuf::U8(v) => {
                for (d, &s) in dst.iter_mut().zip(v) {
                    *d = u16::from(s);
                }
            }
            GreyCodeBuf::U16(v) => {
                dst.copy_from_slice(v);
            }
        }
    }

    fn materialize_shared_codes_to_u16(&mut self) {
        if self.now_codes.is_none() && self.before_codes.is_none() && self.ref_codes.is_none() {
            return;
        }
        self.ensure_u16_planes();
        if let Some(now) = self.now_codes.take() {
            Self::copy_plane_to_u16(&now, &mut self.now);
        }
        if let Some(before) = self.before_codes.take() {
            Self::copy_plane_to_u16(&before, &mut self.before);
        }
        if let Some(reference) = self.ref_codes.take() {
            Self::copy_plane_to_u16(&reference, &mut self.reference);
        }
    }

    /// Updates `O(1)` shared grey-code or lazy luminance / reference metadata during far-history
    /// elision (`SkipAll` / `HoldOnly`) on a non-empty frame (`any_held == true`), keeping
    /// `code_state`, code/luminance arcs, generation counters, and `reference_at` 100% bit-exact
    /// without converting grey codes or computing tile sums.
    fn advance_lazy_metadata_o1(
        &mut self,
        frame: Observed<'_>,
        same_luminance: bool,
        lum_arc: Option<&Arc<Vec<u32>>>,
        grey_arc: Option<&Arc<GreyCodePlane>>,
    ) {
        let had_codes = self.code_state.has_codes();
        if let Some(g_arc) = grey_arc
            && (!had_codes || self.now_codes.is_some())
        {
            self.now_lum = None;
            self.before_lum = None;
            self.ref_lum = None;
            if !same_luminance || !had_codes {
                self.before_codes = self.now_codes.take();
                self.now_codes = Some(Arc::clone(g_arc));
                if had_codes {
                    self.code_state = CodeState::Distinct;
                } else {
                    self.before_codes = Some(Arc::clone(g_arc));
                    self.ref_codes = Some(Arc::clone(g_arc));
                    self.reference_at = frame.number;
                    self.code_state = CodeState::RepeatPending;
                }
                let _ = self.renew_reference(frame);
            } else {
                if !self.code_state.before_equals_now() {
                    self.before_codes = self.now_codes.clone();
                }
                self.code_state = CodeState::RepeatPending;
                let _ = self.renew_reference(frame);
            }
            return;
        }
        let arc = lum_arc.expect("caller checked grey_arc or lum_arc is Some");
        if !same_luminance || !had_codes {
            core::mem::swap(&mut self.before, &mut self.now);
            core::mem::swap(&mut self.before_lum, &mut self.now_lum);
            core::mem::swap(&mut self.before_gen, &mut self.now_gen);
            core::mem::swap(&mut self.before_chunk_gen, &mut self.now_chunk_gen);
            self.gen_counter += 1;
            self.now_gen = self.gen_counter;
            self.now_lum = Some(Arc::clone(arc));
            if had_codes {
                self.code_state = CodeState::Distinct;
            } else {
                self.before_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.before_gen = self.gen_counter;
                self.ref_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.ref_gen = self.gen_counter;
                self.reference_at = frame.number;
                self.code_state = CodeState::RepeatPending;
            }
            let _ = self.renew_reference(frame);
        } else {
            if !self.code_state.before_equals_now() {
                self.before_lum = self.now_lum.clone();
                self.gen_counter += 1;
                self.before_gen = self.gen_counter;
            }
            self.code_state = CodeState::RepeatPending;
            let _ = self.renew_reference(frame);
        }
    }

    /// Like [`Self::observe`], skipping code conversion and repeated sums when
    /// `same_luminance` indicates the luminance plane matches the frame before, and
    /// materializing grey codes lazily only on held chunks (optionally copying already-converted
    /// chunks from a same-photometry `peer`) when `lum_arc` is supplied.
    #[cfg(test)]
    pub(crate) fn observe_with_repeat(
        &mut self,
        frame: Observed<'_>,
        same_luminance: bool,
        map_bands: Option<[u64; 2]>,
        lum_arc: Option<&Arc<Vec<u32>>>,
        peer: Option<&Self>,
        bands: &Bands,
    ) {
        self.observe_with_hint(frame, same_luminance, map_bands, lum_arc, peer, None, bands);
    }

    /// Full observation entry point supporting optional far-history elision (`skip_mode` +
    /// exact `any_held_exact` hint from `PatternDetector::last_non_empty_frame`).
    #[expect(
        clippy::too_many_arguments,
        reason = "forwards to observe_with_hint_and_roles without tile-role skipping"
    )]
    #[cfg(test)]
    pub(crate) fn observe_with_hint(
        &mut self,
        frame: Observed<'_>,
        same_luminance: bool,
        map_bands: Option<[u64; 2]>,
        lum_arc: Option<&Arc<Vec<u32>>>,
        peer: Option<&Self>,
        any_held_exact: Option<bool>,
        bands: &Bands,
    ) {
        self.observe_with_hint_and_roles(
            frame,
            same_luminance,
            map_bands,
            None,
            lum_arc,
            None,
            peer,
            any_held_exact,
            bands,
        );
    }

    /// Full observation entry point supporting optional far-history elision (`skip_mode` +
    /// exact `any_held_exact` hint), optional current-frame `roles` for dropped-tile skipping,
    /// and optional shared precomputed [`GreyCodePlane`] produced in Phase 1.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "fuses hold + shared/lazy grey-code handling and far-history elision regimes while preserving repeat and eager fallback paths"
    )]
    pub(crate) fn observe_with_hint_and_roles(
        &mut self,
        frame: Observed<'_>,
        same_luminance: bool,
        map_bands: Option<[u64; 2]>,
        roles: Option<&[TileRole]>,
        lum_arc: Option<&Arc<Vec<u32>>>,
        grey_arc: Option<&Arc<GreyCodePlane>>,
        peer: Option<&Self>,
        any_held_exact: Option<bool>,
        bands: &Bands,
    ) {
        self.ensure_allocated();
        let reset_empty = |this: &mut Self| {
            this.code_state = CodeState::Empty;
            this.held_col_vertical_edges.fill(0);
            this.band_held_chunks.fill(0);
            this.tile_any_held.fill(0);
            this.now_codes = None;
            this.before_codes = None;
            this.ref_codes = None;
            this.now_lum = None;
            this.before_lum = None;
            this.ref_lum = None;
            this.spare
                .extend(this.frames.drain(..).map(|kept| kept.tiles));
            this.alt_traces.clear();
            this.still.fill(Still::default());
            this.skipped_frames = false;
        };

        let can_use_shared_grey =
            grey_arc.is_some() && (!self.code_state.has_codes() || self.now_codes.is_some());
        if self.history_only
            && self.skip_mode != StillMode::Full
            && let Some(any_held) = any_held_exact
            && (can_use_shared_grey
                || (lum_arc.is_some()
                    && self.num_chunks > 0
                    && (!self.code_state.has_codes() || self.now_lum.is_some())))
        {
            match self.skip_mode {
                StillMode::SkipAll => {
                    self.last_floor = None;
                    if !any_held {
                        if self.band_any_held != [0; 2] {
                            self.held_stale = true;
                            self.band_any_held = [0; 2];
                        }
                        self.hold_through = 0;
                        reset_empty(self);
                        return;
                    }
                    self.held_stale = true;
                    self.skipped_frames = true;
                    self.spare
                        .extend(self.frames.drain(..).map(|kept| kept.tiles));
                    self.alt_traces.clear();
                    self.advance_lazy_metadata_o1(frame, same_luminance, lum_arc, grey_arc);
                    return;
                }
                StillMode::HoldOnly => {
                    self.last_floor = None;
                    if self.held_stale {
                        self.held.fill(0);
                        self.band_any_held = [0; 2];
                        self.band_held_chunks.fill(0);
                        self.tile_any_held.fill(0);
                        self.held_col_vertical_edges.fill(0);
                        self.hold_through = 0;
                        self.held_stale = false;
                    }
                    if !any_held {
                        if self.band_any_held != [0; 2] {
                            self.held.fill(0);
                            self.band_any_held = [0; 2];
                            self.tile_any_held.fill(0);
                        }
                        let height = self.held.len().checked_div(self.width).unwrap_or(0);
                        let num_bands = height.div_ceil(BAND_ROWS);
                        self.hold_through = if num_bands == 0 { 0 } else { u32::MAX };
                        reset_empty(self);
                        return;
                    }
                    let skip_hold = same_luminance && frame.gap_from <= self.hold_through;
                    if !skip_hold {
                        let _ = self.hold(frame, map_bands, roles, false, bands);
                    }
                    self.skipped_frames = true;
                    self.spare
                        .extend(self.frames.drain(..).map(|kept| kept.tiles));
                    self.alt_traces.clear();
                    self.advance_lazy_metadata_o1(frame, same_luminance, lum_arc, grey_arc);
                    return;
                }
                StillMode::Full => {}
            }
        }

        if self.held_stale {
            self.held.fill(0);
            self.band_any_held = [0; 2];
            self.band_held_chunks.fill(0);
            self.tile_any_held.fill(0);
            self.held_col_vertical_edges.fill(0);
            self.hold_through = 0;
            self.held_stale = false;
            if self.skipped_frames {
                self.skip_ambiguous = true;
            }
        }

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
        for tr in &mut self.alt_traces {
            while tr
                .entries
                .front()
                .is_some_and(|&(num, _)| num + 1 < frame.memory_from)
            {
                tr.entries.pop_front();
            }
        }

        // Disable `skip_hold` on the first `Full` frame after elision so `hold` always verifies
        // `any_held` after pre-`hold_warmup` pixels expire.
        let skip_hold =
            !self.skipped_frames && same_luminance && frame.gap_from <= self.hold_through;
        if let Some(g_arc) = grey_arc.filter(|_| can_use_shared_grey) {
            let (any_held, held_changed) = if skip_hold {
                (self.code_state.has_codes(), false)
            } else {
                self.hold(frame, map_bands, roles, true, bands)
            };
            if !any_held {
                reset_empty(self);
                return;
            }
            if same_luminance && self.code_state.has_codes() {
                if !self.code_state.before_equals_now() {
                    self.before_codes = self.now_codes.clone();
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
                let had_codes = self.code_state.has_codes();
                self.before_codes = self.now_codes.take();
                self.now_codes = Some(Arc::clone(g_arc));
                self.now_lum = None;
                self.before_lum = None;
                self.ref_lum = None;
                if had_codes {
                    self.code_state = CodeState::Distinct;
                } else {
                    self.before_codes = Some(Arc::clone(g_arc));
                    self.ref_codes = Some(Arc::clone(g_arc));
                    self.reference_at = frame.number;
                    self.code_state = CodeState::RepeatPending;
                }
                self.sum(bands);
                self.renew_reference(frame);
                self.sum_around();
                if self.code_state == CodeState::RepeatCached {
                    self.code_state = CodeState::RepeatPending;
                }
            }
        } else if !skip_hold
            && (!same_luminance || !self.code_state.has_codes())
            && let Some(arc) = lum_arc
            && self.num_chunks > 0
            && self.now_codes.is_none()
        {
            let height = self.held.len().checked_div(self.width).unwrap_or(0);
            let num_bands = height.div_ceil(BAND_ROWS);
            if num_bands <= 128 && map_bands == Some([0; 2]) && self.band_any_held == [0; 2] {
                self.band_any_held = [0; 2];
                self.hold_through = if num_bands == 0 { 0 } else { u32::MAX };
                reset_empty(self);
                return;
            }
            let had_codes = self.code_state.has_codes();
            core::mem::swap(&mut self.before, &mut self.now);
            core::mem::swap(&mut self.before_lum, &mut self.now_lum);
            core::mem::swap(&mut self.before_gen, &mut self.now_gen);
            core::mem::swap(&mut self.before_chunk_gen, &mut self.now_chunk_gen);
            self.gen_counter += 1;
            self.now_gen = self.gen_counter;
            self.now_lum = Some(Arc::clone(arc));
            if had_codes {
                self.code_state = CodeState::Distinct;
            } else {
                self.before_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.before_gen = self.gen_counter;
                self.ref_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.ref_gen = self.gen_counter;
                self.reference_at = frame.number;
                self.code_state = CodeState::RepeatPending;
            }
            let (any_held, _) =
                self.hold_and_ensure_held_codes(frame, map_bands, roles, peer, bands);
            if !any_held {
                reset_empty(self);
                return;
            }
            self.sum(bands);
            self.renew_reference(frame);
            self.sum_around();
            if self.code_state == CodeState::RepeatCached {
                self.code_state = CodeState::RepeatPending;
            }
        } else if !skip_hold
            && same_luminance
            && self.code_state.has_codes()
            && self.now_lum.is_some()
            && self.num_chunks > 0
        {
            if !self.code_state.before_equals_now() {
                self.before_lum = self.now_lum.clone();
                self.gen_counter += 1;
                self.before_gen = self.gen_counter;
                self.code_state = CodeState::RepeatPending;
            }
            let (any_held, held_changed) =
                self.hold_and_ensure_held_codes(frame, map_bands, roles, peer, bands);
            if !any_held {
                reset_empty(self);
                return;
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
            let (any_held, held_changed) = if skip_hold {
                (self.code_state.has_codes(), false)
            } else {
                self.hold(frame, map_bands, roles, true, bands)
            };
            if !any_held {
                reset_empty(self);
                return;
            }
            if same_luminance && self.code_state.has_codes() {
                if !self.code_state.before_equals_now() {
                    if self.now_codes.is_some() {
                        self.before_codes = self.now_codes.clone();
                    } else if self.now_lum.is_some() {
                        self.before_lum = self.now_lum.clone();
                        self.gen_counter += 1;
                        self.before_gen = self.gen_counter;
                    } else {
                        self.ensure_u16_planes();
                        self.before.copy_from_slice(&self.now);
                    }
                    self.code_state = CodeState::RepeatPending;
                }
                if held_changed || self.code_state != CodeState::RepeatCached {
                    if self.now_codes.is_none() {
                        self.ensure_held_codes(peer, bands);
                    }
                    self.sum(bands);
                    self.sum_around();
                    self.code_state = CodeState::RepeatCached;
                }
                if self.renew_reference(frame) {
                    self.code_state = CodeState::RepeatPending;
                }
            } else {
                self.read_codes(frame, lum_arc, peer, bands);
                self.sum(bands);
                self.renew_reference(frame);
                self.sum_around();
                if self.code_state == CodeState::RepeatCached {
                    self.code_state = CodeState::RepeatPending;
                }
            }
        }
        let new_reading = self.keep(frame.number);
        if self.history_only {
            self.last_floor = None;
        } else if new_reading || expired || self.last_floor != Some(frame.least_change) {
            self.show(frame.least_change, bands);
            self.last_floor = Some(frame.least_change);
        } else if !self.alt_traces.is_empty() {
            self.check_alt_traces(series_floors(frame.least_change));
        }
    }

    fn reset_empty(&mut self) {
        self.code_state = CodeState::Empty;
        self.held_col_vertical_edges.fill(0);
        self.band_held_chunks.fill(0);
        self.tile_any_held.fill(0);
        self.now_codes = None;
        self.before_codes = None;
        self.ref_codes = None;
        self.now_lum = None;
        self.before_lum = None;
        self.ref_lum = None;
        self.spare
            .extend(self.frames.drain(..).map(|kept| kept.tiles));
        self.alt_traces.clear();
        self.still.fill(Still::default());
        self.skipped_frames = false;
    }

    fn compute_band_col_vert(
        held: &[u8],
        width: usize,
        tiles_side: usize,
        tile_cols: usize,
        col_words: usize,
    ) -> ColVertMask {
        let mut col_vert = ColVertMask::new(col_words);
        let mut rows = held.chunks_exact(width);
        if let Some(mut prev_row) = rows.next() {
            let mut set_count = 0_usize;
            for row in rows {
                if set_count == tile_cols {
                    break;
                }
                if row != prev_row {
                    for tc in 0..tile_cols {
                        if col_vert.contains(tc) {
                            continue;
                        }
                        let c0 = tc * tiles_side;
                        let c1 = (c0 + tiles_side).min(width);
                        if row[c0..c1]
                            .iter()
                            .zip(&prev_row[c0..c1])
                            .any(|(&a, &b)| a != 0 && b != 0 && a != b)
                        {
                            col_vert.insert(tc);
                            set_count += 1;
                        }
                    }
                }
                prev_row = row;
            }
        }
        col_vert
    }

    /// Fused per-band presence (`first`, `last`) + hold polarity (`held`) update for frame
    /// `number > 1` (`!can_reuse_map`, `!same_luminance`), skipping tiles where
    /// `now_dropped && bef_dropped && !prev_held_tile`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the planes of a band, its place in the frame and the roles of its tiles"
    )]
    fn presence_and_hold_update_band(
        held: &mut [u8],
        map: &[MapPixel],
        before: &[MapPixel],
        first: &mut [u32],
        last: &mut [u32],
        number: u32,
        gap_from: u32,
        first_row: usize,
        width: usize,
        tiles_side: usize,
        tile_cols: usize,
        col_words: usize,
        chunk_width: usize,
        prev_tile_held: &[u64],
        roles: Option<&[TileRole]>,
        before_roles: Option<&[TileRole]>,
    ) -> BandHoldResult {
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = crate::simd::avx2()
            && !held.is_empty()
            && width != 0
        {
            let mut result = BandHoldResult::none(col_words);
            let place = hold::Place {
                first_row,
                width,
                tiles_side,
                tile_cols,
                chunk_width,
            };
            let planes = hold::Planes {
                held,
                map,
                before,
                first,
                last,
            };
            let roles = hold::Roles {
                now: roles,
                before: before_roles,
                held_before: prev_tile_held,
            };
            hold::update_band(avx2, planes, number, gap_from, place, roles, &mut result);
            return result;
        }
        Self::presence_and_hold_update_band_plain(
            held,
            map,
            before,
            first,
            last,
            number,
            gap_from,
            first_row,
            width,
            tiles_side,
            tile_cols,
            col_words,
            chunk_width,
            prev_tile_held,
            roles,
            before_roles,
        )
    }

    /// [`Self::presence_and_hold_update_band`] a pixel at a time, reading `map`, `before`, and `last`
    /// once in L1.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "fuses per-band update_presence and hold_update_band with tile-role and single-chunk specializations"
    )]
    fn presence_and_hold_update_band_plain(
        held: &mut [u8],
        map: &[MapPixel],
        before: &[MapPixel],
        first: &mut [u32],
        last: &mut [u32],
        number: u32,
        gap_from: u32,
        first_row: usize,
        width: usize,
        tiles_side: usize,
        tile_cols: usize,
        col_words: usize,
        chunk_width: usize,
        prev_tile_held: &[u64],
        roles: Option<&[TileRole]>,
        before_roles: Option<&[TileRole]>,
    ) -> BandHoldResult {
        if held.is_empty() || width == 0 {
            return BandHoldResult {
                any: false,
                changed: false,
                hold_through: u32::MAX,
                band_chunks: 0,
                col_vert: ColVertMask::new(col_words),
                band_tiles: ColVertMask::new(0),
            };
        }
        let mut any = false;
        let mut changed = false;
        let mut hold_through = u32::MAX;
        let mut band_chunks = 0_u64;
        let band_rows = held.len() / width;
        let ty_lo = first_row / tiles_side;
        let ty_hi = (first_row + band_rows - 1) / tiles_side;
        let tile_base = ty_lo * tile_cols;
        let num_band_tiles = (ty_hi - ty_lo + 1) * tile_cols;
        let mut band_tiles = ColVertMask::new(num_band_tiles.div_ceil(64));
        let prev_num = number - 1;
        for r in 0..band_rows {
            let row_off = r * width;
            let held_row = &mut held[row_off..row_off + width];
            let map_row = &map[row_off..row_off + width];
            let bef_row = &before[row_off..row_off + width];
            let first_row_sl = &mut first[row_off..row_off + width];
            let last_row = &mut last[row_off..row_off + width];
            let row_tile_base = ((first_row + r) / tiles_side) * tile_cols;
            for tc in 0..tile_cols {
                let t = row_tile_base + tc;
                let prev_held_tile = prev_tile_held
                    .get(t >> 6)
                    .is_some_and(|&w| ((w >> (t & 63)) & 1) != 0);
                let now_dropped = roles.is_some_and(|rs| rs[t] == TileRole::Dropped);
                let bef_dropped = before_roles.is_some_and(|rs| rs[t] == TileRole::Dropped);
                if now_dropped && bef_dropped && !prev_held_tile {
                    continue;
                }
                let x0 = tc * tiles_side;
                let x1 = (x0 + tiles_side).min(width);
                if x0 >= x1 {
                    continue;
                }
                let c_lo = x0 / chunk_width;
                let single_chunk = x1 <= (c_lo + 1) * chunk_width;
                let mut tile_any = false;
                if single_chunk {
                    if now_dropped && bef_dropped {
                        for x in x0..x1 {
                            let prev = held_row[x];
                            if prev != 0 {
                                let l = last_row[x];
                                if l == 0 || l + 1 < gap_from {
                                    held_row[x] = 0;
                                    changed = true;
                                } else {
                                    hold_through = hold_through.min(l + 1);
                                    tile_any = true;
                                }
                            }
                        }
                    } else if now_dropped {
                        for x in x0..x1 {
                            let l = if bef_row[x].pairs != 0 {
                                last_row[x] = prev_num;
                                prev_num
                            } else {
                                last_row[x]
                            };
                            let prev = held_row[x];
                            if prev != 0 {
                                if l == 0 || l + 1 < gap_from {
                                    held_row[x] = 0;
                                    changed = true;
                                } else {
                                    hold_through = hold_through.min(l + 1);
                                    tile_any = true;
                                }
                            }
                        }
                    } else if bef_dropped {
                        for x in x0..x1 {
                            let m = map_row[x];
                            if m.pairs != 0 {
                                let l = last_row[x];
                                if !(l != 0 && l + 1 >= gap_from) {
                                    first_row_sl[x] = number;
                                }
                                let next = HELD | if m.light() { LIGHT } else { 0 };
                                if next != held_row[x] {
                                    held_row[x] = next;
                                    changed = true;
                                }
                                tile_any = true;
                            } else {
                                let prev = held_row[x];
                                if prev != 0 {
                                    let l = last_row[x];
                                    if l == 0 || l + 1 < gap_from {
                                        held_row[x] = 0;
                                        changed = true;
                                    } else {
                                        hold_through = hold_through.min(l + 1);
                                        tile_any = true;
                                    }
                                }
                            }
                        }
                    } else {
                        for x in x0..x1 {
                            let m = map_row[x];
                            if bef_row[x].pairs != 0 {
                                if m.pairs == 0 {
                                    last_row[x] = prev_num;
                                    let prev = held_row[x];
                                    if prev != 0 {
                                        if prev_num == 0 || prev_num + 1 < gap_from {
                                            held_row[x] = 0;
                                            changed = true;
                                        } else {
                                            hold_through = hold_through.min(prev_num + 1);
                                            tile_any = true;
                                        }
                                    }
                                } else {
                                    let next = HELD | if m.light() { LIGHT } else { 0 };
                                    if next != held_row[x] {
                                        held_row[x] = next;
                                        changed = true;
                                    }
                                    tile_any = true;
                                }
                            } else if m.pairs != 0 {
                                let l = last_row[x];
                                if !(l != 0 && l + 1 >= gap_from) {
                                    first_row_sl[x] = number;
                                }
                                let next = HELD | if m.light() { LIGHT } else { 0 };
                                if next != held_row[x] {
                                    held_row[x] = next;
                                    changed = true;
                                }
                                tile_any = true;
                            } else {
                                let prev = held_row[x];
                                if prev != 0 {
                                    let l = last_row[x];
                                    if l == 0 || l + 1 < gap_from {
                                        held_row[x] = 0;
                                        changed = true;
                                    } else {
                                        hold_through = hold_through.min(l + 1);
                                        tile_any = true;
                                    }
                                }
                            }
                        }
                    }
                    if tile_any {
                        any = true;
                        band_chunks |= 1_u64 << c_lo;
                        band_tiles.insert(t - tile_base);
                    }
                } else {
                    let mut cur_chunk = c_lo;
                    let mut next_chunk_x = (c_lo + 1) * chunk_width;
                    for x in x0..x1 {
                        if x >= next_chunk_x {
                            cur_chunk += 1;
                            next_chunk_x += chunk_width;
                        }
                        let m = map_row[x];
                        let is_held = if bef_row[x].pairs != 0 {
                            if m.pairs == 0 {
                                last_row[x] = prev_num;
                                let prev = held_row[x];
                                if prev == 0 {
                                    false
                                } else if prev_num == 0 || prev_num + 1 < gap_from {
                                    held_row[x] = 0;
                                    changed = true;
                                    false
                                } else {
                                    hold_through = hold_through.min(prev_num + 1);
                                    true
                                }
                            } else {
                                let next = HELD | if m.light() { LIGHT } else { 0 };
                                if next != held_row[x] {
                                    held_row[x] = next;
                                    changed = true;
                                }
                                true
                            }
                        } else if m.pairs != 0 {
                            let l = last_row[x];
                            if !(l != 0 && l + 1 >= gap_from) {
                                first_row_sl[x] = number;
                            }
                            let next = HELD | if m.light() { LIGHT } else { 0 };
                            if next != held_row[x] {
                                held_row[x] = next;
                                changed = true;
                            }
                            true
                        } else {
                            let prev = held_row[x];
                            if prev == 0 {
                                false
                            } else {
                                let l = last_row[x];
                                if l == 0 || l + 1 < gap_from {
                                    held_row[x] = 0;
                                    changed = true;
                                    false
                                } else {
                                    hold_through = hold_through.min(l + 1);
                                    true
                                }
                            }
                        };
                        if is_held {
                            tile_any = true;
                            band_chunks |= 1_u64 << cur_chunk;
                        }
                    }
                    if tile_any {
                        any = true;
                        band_tiles.insert(t - tile_base);
                    }
                }
            }
        }
        let col_vert = if any {
            Self::compute_band_col_vert(held, width, tiles_side, tile_cols, col_words)
        } else {
            ColVertMask::new(col_words)
        };
        BandHoldResult {
            any,
            changed,
            hold_through,
            band_chunks,
            col_vert,
            band_tiles,
        }
    }

    /// Fused Phase-2a pass updating presence (`first`, `last`), stillness `held` polarity, and
    /// lazy held-chunk grey codes in a single band-parallel pass (eliminating a full-frame
    /// `map + last` DRAM read and one Rayon barrier per detector per frame).
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "fuses presence update, stillness hold update, and lazy grey-code materialization in one bands.run pass"
    )]
    pub(crate) fn fused_presence_and_hold(
        &mut self,
        number: u32,
        gap_from: u32,
        memory_from: u32,
        map: &[MapPixel],
        before: &[MapPixel],
        first: &mut [u32],
        last: &mut [u32],
        band_has_map: [u64; 2],
        band_has_before: [u64; 2],
        roles: Option<&[TileRole]>,
        before_roles: Option<&[TileRole]>,
        lum_arc: Option<&Arc<Vec<u32>>>,
        grey_arc: Option<&Arc<GreyCodePlane>>,
        peer: Option<&Self>,
        bands: &Bands,
    ) -> FusedHoldOutcome {
        self.ensure_allocated();
        if self.held_stale {
            self.held.fill(0);
            self.band_any_held = [0; 2];
            self.band_held_chunks.fill(0);
            self.tile_any_held.fill(0);
            self.held_col_vertical_edges.fill(0);
            self.hold_through = 0;
            self.held_stale = false;
            if self.skipped_frames {
                self.skip_ambiguous = true;
            }
        }
        let mut expired = false;
        while self
            .frames
            .front()
            .is_some_and(|kept| kept.number + 1 < memory_from)
        {
            expired = true;
            self.spare
                .extend(self.frames.pop_front().map(|kept| kept.tiles));
        }
        for tr in &mut self.alt_traces {
            while tr
                .entries
                .front()
                .is_some_and(|&(num, _)| num + 1 < memory_from)
            {
                tr.entries.pop_front();
            }
        }

        let width = self.width;
        let tiles_side = self.tiles.side;
        let tile_cols = self.tiles.columns;
        let tile_count = self.tiles.count();
        let col_words = self.held_col_vertical_edges.len();
        let chunk_width = self.chunk_width;
        let num_chunks = self.num_chunks;
        let prev_held = self.band_any_held;
        let roles = roles.filter(|r| r.len() == tile_count);
        let before_roles = before_roles.filter(|r| r.len() == tile_count);
        let height = self.held.len().checked_div(width).unwrap_or(0);
        let num_bands = height.div_ceil(BAND_ROWS);

        if num_bands <= 128 && band_has_map == [0; 2] && prev_held == [0; 2] {
            if band_has_before != [0; 2] {
                let prev_num = number - 1;
                let jobs = bands
                    .of(before)
                    .zip(bands.of_mut(last))
                    .enumerate()
                    .collect();
                bands.run(jobs, |(b, (bef_band, last_band))| {
                    if ((band_has_before[b >> 6] >> (b & 63)) & 1) == 0 {
                        return;
                    }
                    if let Some(br) = before_roles {
                        let first_row = b * BAND_ROWS;
                        let rows = bef_band.len() / width;
                        for r in 0..rows {
                            let ty = (first_row + r) / tiles_side;
                            let row_off = r * width;
                            let role_base = ty * tile_cols;
                            for tx in 0..tile_cols {
                                if br[role_base + tx] == TileRole::Dropped {
                                    continue;
                                }
                                let x0 = tx * tiles_side;
                                let x1 = (x0 + tiles_side).min(width);
                                for x in x0..x1 {
                                    if bef_band[row_off + x].pairs != 0 {
                                        last_band[row_off + x] = prev_num;
                                    }
                                }
                            }
                        }
                    } else {
                        for (dst, px) in last_band.iter_mut().zip(bef_band) {
                            if px.pairs != 0 {
                                *dst = prev_num;
                            }
                        }
                    }
                });
            }
            self.band_any_held = [0; 2];
            self.band_held_chunks.fill(0);
            self.tile_any_held.fill(0);
            self.hold_through = if num_bands == 0 { 0 } else { u32::MAX };
            self.held_col_vertical_edges.fill(0);
            return FusedHoldOutcome {
                any_held: false,
                expired,
                codes_materialized: true,
            };
        }

        let active_mask = [
            band_has_map[0] | band_has_before[0] | prev_held[0],
            band_has_map[1] | band_has_before[1] | prev_held[1],
        ];
        let prev_tile_held = self.tile_any_held.as_slice();

        if let Some(g_arc) = grey_arc
            && (!self.code_state.has_codes() || self.now_codes.is_some())
        {
            let had_codes = self.code_state.has_codes();
            self.before_codes = self.now_codes.take();
            self.now_codes = Some(Arc::clone(g_arc));
            self.now_lum = None;
            self.before_lum = None;
            self.ref_lum = None;
            if had_codes {
                self.code_state = CodeState::Distinct;
            } else {
                self.before_codes = Some(Arc::clone(g_arc));
                self.ref_codes = Some(Arc::clone(g_arc));
                self.reference_at = number;
                self.code_state = CodeState::RepeatPending;
            }
            let jobs = bands
                .of_mut(&mut self.held)
                .zip(bands.of(map))
                .zip(bands.of(before))
                .zip(bands.of_mut(first))
                .zip(bands.of_mut(last))
                .enumerate()
                .collect();
            let flags = bands.run(jobs, |(b, ((((held, map_b), bef_b), first_b), last_b))| {
                if b < 128 && ((active_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                    return BandHoldResult {
                        any: false,
                        changed: false,
                        hold_through: u32::MAX,
                        band_chunks: 0,
                        col_vert: ColVertMask::new(col_words),
                        band_tiles: ColVertMask::new(0),
                    };
                }
                Self::presence_and_hold_update_band(
                    held,
                    map_b,
                    bef_b,
                    first_b,
                    last_b,
                    number,
                    gap_from,
                    b * BAND_ROWS,
                    width,
                    tiles_side,
                    tile_cols,
                    col_words,
                    chunk_width,
                    prev_tile_held,
                    roles,
                    before_roles,
                )
            });
            let (any_held, _) = self.finish_hold_flags(&flags, true);
            FusedHoldOutcome {
                any_held,
                expired,
                codes_materialized: true,
            }
        } else if let Some(arc) = lum_arc
            && num_chunks > 0
            && self.now_codes.is_none()
        {
            self.ensure_u16_planes();
            let prev_tile_held = self.tile_any_held.as_slice();
            let had_codes = self.code_state.has_codes();
            core::mem::swap(&mut self.before, &mut self.now);
            core::mem::swap(&mut self.before_lum, &mut self.now_lum);
            core::mem::swap(&mut self.before_gen, &mut self.now_gen);
            core::mem::swap(&mut self.before_chunk_gen, &mut self.now_chunk_gen);
            self.gen_counter += 1;
            self.now_gen = self.gen_counter;
            self.now_lum = Some(Arc::clone(arc));
            if had_codes {
                self.code_state = CodeState::Distinct;
            } else {
                self.before_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.before_gen = self.gen_counter;
                self.ref_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.ref_gen = self.gen_counter;
                self.reference_at = number;
                self.code_state = CodeState::RepeatPending;
            }
            let now_lum = self.now_lum.as_deref().expect("set above");
            let grey = &self.grey;
            let now_gen = self.now_gen;
            let before_gen = self.before_gen;
            let ref_gen = self.ref_gen;
            let need_before = !self.code_state.before_equals_now();
            let before_lum = self.before_lum.as_deref();
            let ref_lum = self.ref_lum.as_deref();
            let usable_peer = peer.filter(|p| {
                p.width == width
                    && p.num_chunks == num_chunks
                    && p.chunk_width == chunk_width
                    && p.now.len() == self.now.len()
            });
            let peer_now = Self::peer_plane_for(usable_peer, now_lum);
            let peer_before = before_lum
                .map(Vec::as_slice)
                .and_then(|bl| Self::peer_plane_for(usable_peer, bl));
            let peer_ref = ref_lum
                .map(Vec::as_slice)
                .and_then(|rl| Self::peer_plane_for(usable_peer, rl));

            let jobs = bands
                .of_mut(&mut self.held)
                .zip(bands.of(map))
                .zip(bands.of(before))
                .zip(bands.of_mut(first))
                .zip(bands.of_mut(last))
                .zip(bands.of_mut(&mut self.now))
                .zip(bands.of_mut(&mut self.before))
                .zip(bands.of_mut(&mut self.reference))
                .zip(self.now_chunk_gen.chunks_exact_mut(num_chunks))
                .zip(self.before_chunk_gen.chunks_exact_mut(num_chunks))
                .zip(self.ref_chunk_gen.chunks_exact_mut(num_chunks))
                .enumerate()
                .collect();
            let flags = bands.run(
                jobs,
                |(
                    b,
                    (
                        (
                            (
                                (
                                    ((((((held, map_b), bef_b), first_b), last_b), now_c), bef_c),
                                    ref_c,
                                ),
                                ng,
                            ),
                            bg,
                        ),
                        rg,
                    ),
                )| {
                    if b < 128 && ((active_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                        return BandHoldResult {
                            any: false,
                            changed: false,
                            hold_through: u32::MAX,
                            band_chunks: 0,
                            col_vert: ColVertMask::new(col_words),
                            band_tiles: ColVertMask::new(0),
                        };
                    }
                    let flag = Self::presence_and_hold_update_band(
                        held,
                        map_b,
                        bef_b,
                        first_b,
                        last_b,
                        number,
                        gap_from,
                        b * BAND_ROWS,
                        width,
                        tiles_side,
                        tile_cols,
                        col_words,
                        chunk_width,
                        prev_tile_held,
                        roles,
                        before_roles,
                    );
                    let mask = flag.band_chunks;
                    if mask != 0 {
                        Self::materialize_band_held_codes(
                            grey,
                            width,
                            chunk_width,
                            num_chunks,
                            b,
                            mask,
                            now_c,
                            bef_c,
                            ref_c,
                            ng,
                            bg,
                            rg,
                            now_gen,
                            before_gen,
                            ref_gen,
                            need_before,
                            now_lum,
                            before_lum.map(Vec::as_slice),
                            ref_lum.map(Vec::as_slice),
                            peer_now,
                            peer_before,
                            peer_ref,
                        );
                    }
                    flag
                },
            );
            let (any_held, _) = self.finish_hold_flags(&flags, true);
            FusedHoldOutcome {
                any_held,
                expired,
                codes_materialized: true,
            }
        } else {
            let jobs = bands
                .of_mut(&mut self.held)
                .zip(bands.of(map))
                .zip(bands.of(before))
                .zip(bands.of_mut(first))
                .zip(bands.of_mut(last))
                .enumerate()
                .collect();
            let flags = bands.run(jobs, |(b, ((((held, map_b), bef_b), first_b), last_b))| {
                if b < 128 && ((active_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                    return BandHoldResult {
                        any: false,
                        changed: false,
                        hold_through: u32::MAX,
                        band_chunks: 0,
                        col_vert: ColVertMask::new(col_words),
                        band_tiles: ColVertMask::new(0),
                    };
                }
                Self::presence_and_hold_update_band(
                    held,
                    map_b,
                    bef_b,
                    first_b,
                    last_b,
                    number,
                    gap_from,
                    b * BAND_ROWS,
                    width,
                    tiles_side,
                    tile_cols,
                    col_words,
                    chunk_width,
                    prev_tile_held,
                    roles,
                    before_roles,
                )
            });
            let (any_held, _) = self.finish_hold_flags(&flags, true);
            FusedHoldOutcome {
                any_held,
                expired,
                codes_materialized: false,
            }
        }
    }

    /// Completes stillness observation in Phase 2b after [`Self::fused_presence_and_hold`] has
    /// already updated `held` (and optionally bound shared or materialized held-chunk grey codes).
    pub(crate) fn finish_after_fused_hold(
        &mut self,
        frame: Observed<'_>,
        lum_arc: Option<&Arc<Vec<u32>>>,
        peer: Option<&Self>,
        outcome: FusedHoldOutcome,
        bands: &Bands,
    ) {
        if !outcome.any_held {
            self.reset_empty();
            return;
        }
        if !outcome.codes_materialized {
            self.read_codes(frame, lum_arc, peer, bands);
        }
        self.sum(bands);
        self.renew_reference(frame);
        self.sum_around();
        if self.code_state == CodeState::RepeatCached {
            self.code_state = CodeState::RepeatPending;
        }
        let new_reading = self.keep(frame.number);
        if self.history_only {
            self.last_floor = None;
        } else if new_reading || outcome.expired || self.last_floor != Some(frame.least_change) {
            self.show(frame.least_change, bands);
            self.last_floor = Some(frame.least_change);
        } else if !self.alt_traces.is_empty() {
            self.check_alt_traces(series_floors(frame.least_change));
        }
    }

    /// Updates one band's `held` polarity mask from `map` and `last`, skipping dropped tiles
    /// that had no previously held pixels, and returning a [`BandHoldResult`].
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "per-band hold polarity kernel shared by hold and fused hold_and_ensure_held_codes"
    )]
    fn hold_update_band(
        held: &mut [u8],
        map: &[MapPixel],
        last: &[u32],
        gap_from: u32,
        first_row: usize,
        width: usize,
        tiles_side: usize,
        tile_cols: usize,
        col_words: usize,
        chunk_width: usize,
        need_col_vert: bool,
        prev_tile_held: &[u64],
        roles: Option<&[TileRole]>,
    ) -> BandHoldResult {
        if held.is_empty() || width == 0 {
            return BandHoldResult {
                any: false,
                changed: false,
                hold_through: u32::MAX,
                band_chunks: 0,
                col_vert: ColVertMask::new(col_words),
                band_tiles: ColVertMask::new(0),
            };
        }
        let mut any = false;
        let mut changed = false;
        let mut hold_through = u32::MAX;
        let mut band_chunks = 0_u64;
        let band_rows = held.len() / width;
        let ty_lo = first_row / tiles_side;
        let ty_hi = (first_row + band_rows - 1) / tiles_side;
        let tile_base = ty_lo * tile_cols;
        let num_band_tiles = (ty_hi - ty_lo + 1) * tile_cols;
        let mut band_tiles = ColVertMask::new(num_band_tiles.div_ceil(64));
        for r in 0..band_rows {
            let row_off = r * width;
            let held_row = &mut held[row_off..row_off + width];
            let map_row = &map[row_off..row_off + width];
            let last_row = &last[row_off..row_off + width];
            let row_tile_base = ((first_row + r) / tiles_side) * tile_cols;
            for tc in 0..tile_cols {
                let t = row_tile_base + tc;
                let prev_held_tile = prev_tile_held
                    .get(t >> 6)
                    .is_some_and(|&w| ((w >> (t & 63)) & 1) != 0);
                if roles.is_some_and(|rs| rs[t] == TileRole::Dropped) && !prev_held_tile {
                    continue;
                }
                let x0 = tc * tiles_side;
                let x1 = (x0 + tiles_side).min(width);
                if x0 >= x1 {
                    continue;
                }
                let c_lo = x0 / chunk_width;
                let single_chunk = x1 <= (c_lo + 1) * chunk_width;
                let mut tile_any = false;
                if single_chunk {
                    for x in x0..x1 {
                        let prev = held_row[x];
                        let m = map_row[x];
                        let h = if m.pairs != 0 {
                            let next = HELD | if m.light() { LIGHT } else { 0 };
                            if next != prev {
                                held_row[x] = next;
                                changed = true;
                            }
                            next
                        } else if prev == 0 {
                            0
                        } else {
                            let l = last_row[x];
                            if l == 0 || l + 1 < gap_from {
                                held_row[x] = 0;
                                changed = true;
                                0
                            } else {
                                hold_through = hold_through.min(l + 1);
                                prev
                            }
                        };
                        tile_any |= h != 0;
                    }
                    if tile_any {
                        any = true;
                        band_chunks |= 1_u64 << c_lo;
                        band_tiles.insert(t - tile_base);
                    }
                } else {
                    let mut cur_chunk = c_lo;
                    let mut next_chunk_x = (c_lo + 1) * chunk_width;
                    for x in x0..x1 {
                        if x >= next_chunk_x {
                            cur_chunk += 1;
                            next_chunk_x += chunk_width;
                        }
                        let prev = held_row[x];
                        let m = map_row[x];
                        let h = if m.pairs != 0 {
                            let next = HELD | if m.light() { LIGHT } else { 0 };
                            if next != prev {
                                held_row[x] = next;
                                changed = true;
                            }
                            next
                        } else if prev == 0 {
                            0
                        } else {
                            let l = last_row[x];
                            if l == 0 || l + 1 < gap_from {
                                held_row[x] = 0;
                                changed = true;
                                0
                            } else {
                                hold_through = hold_through.min(l + 1);
                                prev
                            }
                        };
                        if h != 0 {
                            tile_any = true;
                            band_chunks |= 1_u64 << cur_chunk;
                        }
                    }
                    if tile_any {
                        any = true;
                        band_tiles.insert(t - tile_base);
                    }
                }
            }
        }
        let col_vert = if any && need_col_vert {
            Self::compute_band_col_vert(held, width, tiles_side, tile_cols, col_words)
        } else {
            ColVertMask::new(col_words)
        };
        BandHoldResult {
            any,
            changed,
            hold_through,
            band_chunks,
            col_vert,
            band_tiles,
        }
    }

    /// Commits per-band `hold` summaries into `self` and scans inter-band vertical edges.
    fn finish_hold_flags(&mut self, flags: &[BandHoldResult], need_col_vert: bool) -> (bool, bool) {
        let width = self.width;
        let tiles_side = self.tiles.side;
        let tile_cols = self.tiles.columns;
        let tile_count = self.tiles.count();
        let height = self.held.len().checked_div(width).unwrap_or(0);
        let mut next_held = [0_u64; 2];
        self.held_col_vertical_edges.fill(0);
        if self.band_held_chunks.len() != flags.len() {
            self.band_held_chunks.resize(flags.len(), 0);
        }
        let tile_words = tile_count.div_ceil(64);
        if self.tile_any_held.len() != tile_words {
            self.tile_any_held.resize(tile_words, 0);
        }
        self.tile_any_held.fill(0);
        for (b, res) in flags.iter().enumerate() {
            self.band_held_chunks[b] = res.band_chunks;
            if res.any {
                if b < 128 {
                    next_held[b >> 6] |= 1_u64 << (b & 63);
                }
                if need_col_vert {
                    res.col_vert.or_into(&mut self.held_col_vertical_edges);
                }
                let first_row = b * BAND_ROWS;
                if first_row < height {
                    let band_rows = (height - first_row).min(BAND_ROWS);
                    let ty_lo = first_row / tiles_side;
                    let ty_hi = (first_row + band_rows - 1) / tiles_side;
                    let tile_base = ty_lo * tile_cols;
                    let num_band_tiles = (ty_hi - ty_lo + 1) * tile_cols;
                    for (wi, &word) in res.band_tiles.as_slice().iter().enumerate() {
                        let mut m = word;
                        while m != 0 {
                            let bit = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let rel = wi * 64 + bit;
                            if rel < num_band_tiles {
                                let t = tile_base + rel;
                                if t < tile_count {
                                    self.tile_any_held[t >> 6] |= 1_u64 << (t & 63);
                                }
                            }
                        }
                    }
                }
            }
        }
        if flags.len() > 128 {
            next_held = [!0; 2];
        }
        self.band_any_held = next_held;
        let any = flags.iter().any(|r| r.any);
        let changed = flags.iter().any(|r| r.changed);
        self.hold_through = flags.iter().map(|r| r.hold_through).min().unwrap_or(0);
        if any && need_col_vert {
            let mut set_count: usize = self
                .held_col_vertical_edges
                .iter()
                .map(|w| w.count_ones() as usize)
                .sum();
            for boundary in (BAND_ROWS..height).step_by(BAND_ROWS) {
                if set_count >= tile_cols {
                    break;
                }
                let b = boundary / BAND_ROWS;
                if b < 128
                    && (((next_held[(b - 1) >> 6] >> ((b - 1) & 63)) & 1) == 0
                        || ((next_held[b >> 6] >> (b & 63)) & 1) == 0)
                {
                    continue;
                }
                let above = &self.held[(boundary - 1) * width..boundary * width];
                let below = &self.held[boundary * width..(boundary + 1) * width];
                if above != below {
                    for tc in 0..tile_cols {
                        if ((self.held_col_vertical_edges[tc >> 6] >> (tc & 63)) & 1) != 0 {
                            continue;
                        }
                        let c0 = tc * tiles_side;
                        let c1 = (c0 + tiles_side).min(width);
                        if above[c0..c1]
                            .iter()
                            .zip(&below[c0..c1])
                            .any(|(&a, &b)| a != 0 && b != 0 && a != b)
                        {
                            self.held_col_vertical_edges[tc >> 6] |= 1_u64 << (tc & 63);
                            set_count += 1;
                        }
                    }
                }
            }
        }
        (any, changed)
    }

    /// Holds the polarity of every pattern pixel, and of every pixel that was one a gap ago:
    /// compression can hide a pattern from the frame map for a frame or two while the stripes
    /// stay where they are. Returns `(any_held, held_changed)`.
    fn hold(
        &mut self,
        frame: Observed<'_>,
        map_bands: Option<[u64; 2]>,
        roles: Option<&[TileRole]>,
        need_col_vert: bool,
        bands: &Bands,
    ) -> (bool, bool) {
        let width = self.width;
        let tiles_side = self.tiles.side;
        let tile_cols = self.tiles.columns;
        let col_words = self.held_col_vertical_edges.len();
        let chunk_width = self.chunk_width;
        let prev_held = self.band_any_held;
        let roles = roles.filter(|r| r.len() == self.tiles.count());
        let height = self.held.len().checked_div(width).unwrap_or(0);
        let num_bands = height.div_ceil(BAND_ROWS);
        if num_bands <= 128 && map_bands == Some([0; 2]) && prev_held == [0; 2] {
            self.band_any_held = [0; 2];
            self.band_held_chunks.fill(0);
            self.tile_any_held.fill(0);
            self.hold_through = if num_bands == 0 { 0 } else { u32::MAX };
            self.held_col_vertical_edges.fill(0);
            return (false, false);
        }
        let prev_tile_held = self.tile_any_held.as_slice();
        let jobs = bands
            .of_mut(&mut self.held)
            .zip(bands.of(frame.map))
            .zip(bands.of(frame.last))
            .enumerate()
            .collect();
        let flags = bands.run(jobs, |(b, ((held, map), last))| {
            if b < 128
                && let Some(mb) = map_bands
                && ((prev_held[b >> 6] | mb[b >> 6]) >> (b & 63)) & 1 == 0
            {
                return BandHoldResult {
                    any: false,
                    changed: false,
                    hold_through: u32::MAX,
                    band_chunks: 0,
                    col_vert: ColVertMask::new(col_words),
                    band_tiles: ColVertMask::new(0),
                };
            }
            Self::hold_update_band(
                held,
                map,
                last,
                frame.gap_from,
                b * BAND_ROWS,
                width,
                tiles_side,
                tile_cols,
                col_words,
                chunk_width,
                need_col_vert,
                prev_tile_held,
                roles,
            )
        });
        self.finish_hold_flags(&flags, need_col_vert)
    }

    /// Fused single-pass `hold` + `ensure_held_codes`: updates each band's `held` mask and
    /// immediately materializes any missing held chunks' `now`/`before`/`reference` grey codes
    /// in the same band pass (eliminating a full thread-pool barrier and re-traversal of
    /// `band_held_chunks`, while preserving peer `GreyCodes` sharing 100%).
    #[expect(
        clippy::too_many_lines,
        reason = "fuses per-band hold update and lazy held-chunk grey-code materialization into one bands.run pass"
    )]
    fn hold_and_ensure_held_codes(
        &mut self,
        frame: Observed<'_>,
        map_bands: Option<[u64; 2]>,
        roles: Option<&[TileRole]>,
        peer: Option<&Self>,
        bands: &Bands,
    ) -> (bool, bool) {
        let width = self.width;
        let tiles_side = self.tiles.side;
        let tile_cols = self.tiles.columns;
        let col_words = self.held_col_vertical_edges.len();
        let chunk_width = self.chunk_width;
        let num_chunks = self.num_chunks;
        let prev_held = self.band_any_held;
        let roles = roles.filter(|r| r.len() == self.tiles.count());
        let height = self.held.len().checked_div(width).unwrap_or(0);
        let num_bands = height.div_ceil(BAND_ROWS);
        if num_bands <= 128 && map_bands == Some([0; 2]) && prev_held == [0; 2] {
            self.band_any_held = [0; 2];
            self.band_held_chunks.fill(0);
            self.tile_any_held.fill(0);
            self.hold_through = if num_bands == 0 { 0 } else { u32::MAX };
            self.held_col_vertical_edges.fill(0);
            return (false, false);
        }
        if self.now_lum.is_none() {
            return self.hold(frame, map_bands, roles, true, bands);
        }
        self.ensure_u16_planes();
        let now_lum = self.now_lum.as_deref().expect("checked above");
        let prev_tile_held = self.tile_any_held.as_slice();
        let grey = &self.grey;
        let now_gen = self.now_gen;
        let before_gen = self.before_gen;
        let ref_gen = self.ref_gen;
        let need_before = !self.code_state.before_equals_now();
        let before_lum = self.before_lum.as_deref();
        let ref_lum = self.ref_lum.as_deref();
        let usable_peer = peer.filter(|p| {
            p.width == width
                && p.num_chunks == num_chunks
                && p.chunk_width == chunk_width
                && p.now.len() == self.now.len()
        });
        let peer_now = Self::peer_plane_for(usable_peer, now_lum);
        let peer_before = before_lum
            .map(Vec::as_slice)
            .and_then(|bl| Self::peer_plane_for(usable_peer, bl));
        let peer_ref = ref_lum
            .map(Vec::as_slice)
            .and_then(|rl| Self::peer_plane_for(usable_peer, rl));

        let jobs = bands
            .of_mut(&mut self.held)
            .zip(bands.of(frame.map))
            .zip(bands.of(frame.last))
            .zip(bands.of_mut(&mut self.now))
            .zip(bands.of_mut(&mut self.before))
            .zip(bands.of_mut(&mut self.reference))
            .zip(self.now_chunk_gen.chunks_exact_mut(num_chunks))
            .zip(self.before_chunk_gen.chunks_exact_mut(num_chunks))
            .zip(self.ref_chunk_gen.chunks_exact_mut(num_chunks))
            .enumerate()
            .collect();
        let flags = bands.run(
            jobs,
            |(b, ((((((((held, map), last), now_c), bef_c), ref_c), ng), bg), rg))| {
                if b < 128
                    && let Some(mb) = map_bands
                    && ((prev_held[b >> 6] | mb[b >> 6]) >> (b & 63)) & 1 == 0
                {
                    return BandHoldResult {
                        any: false,
                        changed: false,
                        hold_through: u32::MAX,
                        band_chunks: 0,
                        col_vert: ColVertMask::new(col_words),
                        band_tiles: ColVertMask::new(0),
                    };
                }
                let flag = Self::hold_update_band(
                    held,
                    map,
                    last,
                    frame.gap_from,
                    b * BAND_ROWS,
                    width,
                    tiles_side,
                    tile_cols,
                    col_words,
                    chunk_width,
                    true,
                    prev_tile_held,
                    roles,
                );
                let mask = flag.band_chunks;
                if mask != 0 {
                    Self::materialize_band_held_codes(
                        grey,
                        width,
                        chunk_width,
                        num_chunks,
                        b,
                        mask,
                        now_c,
                        bef_c,
                        ref_c,
                        ng,
                        bg,
                        rg,
                        now_gen,
                        before_gen,
                        ref_gen,
                        need_before,
                        now_lum,
                        before_lum.map(Vec::as_slice),
                        ref_lum.map(Vec::as_slice),
                        peer_now,
                        peer_before,
                        peer_ref,
                    );
                }
                flag
            },
        );
        self.finish_hold_flags(&flags, true)
    }

    /// Converts luminance to grey codes for a single band slice.
    fn convert_band_codes(grey: &GreyCodes, width: usize, codes: &mut [u16], luminance: &[u32]) {
        Self::convert_band_columns(grey, width, codes, luminance, 0, width);
    }

    /// Converts luminance to grey codes for columns `x0..x1` of every row in a band slice.
    fn convert_band_columns(
        grey: &GreyCodes,
        width: usize,
        codes: &mut [u16],
        luminance: &[u32],
        x0: usize,
        x1: usize,
    ) {
        let span = x1 - x0;
        let mut prev_lum: Option<&[u32]> = None;
        let mut prev_code_start = 0;
        for row_idx in 0..luminance.len() / width {
            let start = row_idx * width + x0;
            let lum_row = &luminance[start..start + span];
            if prev_lum == Some(lum_row) {
                codes.copy_within(prev_code_start..prev_code_start + span, start);
                continue;
            }
            let code_row = &mut codes[start..start + span];
            for (code, &lum) in code_row.iter_mut().zip(lum_row) {
                *code = grey.code(lum);
            }
            prev_lum = Some(lum_row);
            prev_code_start = start;
        }
    }

    /// Copies grey codes for columns `x0..x1` of every row in a band slice.
    fn copy_band_columns(width: usize, dst: &mut [u16], src: &[u16], x0: usize, x1: usize) {
        let span = x1 - x0;
        for row_idx in 0..dst.len() / width {
            let start = row_idx * width + x0;
            dst[start..start + span].copy_from_slice(&src[start..start + span]);
        }
    }

    /// Looks up a matching grey-code plane on a same-photometry `peer` for `target`.
    fn peer_plane_for<'a>(
        usable_peer: Option<&'a Self>,
        target: &[u32],
    ) -> Option<(&'a [u16], &'a [u64], u64)> {
        let p = usable_peer?;
        if p.now_lum
            .as_deref()
            .is_some_and(|pl| core::ptr::eq(pl.as_ptr(), target.as_ptr()))
        {
            return Some((&p.now, &p.now_chunk_gen, p.now_gen));
        }
        if p.before_lum
            .as_deref()
            .is_some_and(|pl| core::ptr::eq(pl.as_ptr(), target.as_ptr()))
        {
            return Some((&p.before, &p.before_chunk_gen, p.before_gen));
        }
        if p.ref_lum
            .as_deref()
            .is_some_and(|pl| core::ptr::eq(pl.as_ptr(), target.as_ptr()))
        {
            return Some((&p.reference, &p.ref_chunk_gen, p.ref_gen));
        }
        None
    }

    /// Materializes missing chunks of `now`, `before` (when distinct), and `reference` for one
    /// band slice, optionally copying already-materialized chunks from `peer_*`.
    #[expect(
        clippy::too_many_arguments,
        reason = "band-local lazy grey-code materialization shared by ensure_held_codes and hold_and_ensure_held_codes"
    )]
    fn materialize_band_held_codes(
        grey: &GreyCodes,
        width: usize,
        chunk_width: usize,
        num_chunks: usize,
        band_idx: usize,
        mask: u64,
        now_c: &mut [u16],
        bef_c: &mut [u16],
        ref_c: &mut [u16],
        ng: &mut [u64],
        bg: &mut [u64],
        rg: &mut [u64],
        now_gen: u64,
        before_gen: u64,
        ref_gen: u64,
        need_before: bool,
        now_lum: &[u32],
        before_lum: Option<&[u32]>,
        ref_lum: Option<&[u32]>,
        peer_now: Option<(&[u16], &[u64], u64)>,
        peer_before: Option<(&[u16], &[u64], u64)>,
        peer_ref: Option<(&[u16], &[u64], u64)>,
    ) {
        let start = Bands::first_row(band_idx) * width;
        let end = start + now_c.len();
        let gen_base = band_idx * num_chunks;

        // Helper: materialize missing chunks for one target plane using contiguous runs.
        let materialize = |dst: &mut [u16],
                           dst_gen: &mut [u64],
                           target_gen: u64,
                           lum: &[u32],
                           same_a: Option<&[u16]>,
                           same_b: Option<(&[u16], &[u64], u64)>,
                           peer_src: Option<(&[u16], &[u64], u64)>| {
            let mut convert_mask = 0_u64;
            let mut m = mask;
            while m != 0 {
                let c = m.trailing_zeros() as usize;
                m &= m - 1;
                if dst_gen[c] == target_gen {
                    continue;
                }
                let x0 = c * chunk_width;
                let x1 = (x0 + chunk_width).min(width);
                if let Some(src_a) = same_a {
                    Self::copy_band_columns(width, dst, src_a, x0, x1);
                    dst_gen[c] = target_gen;
                } else if let Some((src_b, b_gen, b_target)) = same_b
                    && b_gen[c] == b_target
                {
                    Self::copy_band_columns(width, dst, src_b, x0, x1);
                    dst_gen[c] = target_gen;
                } else if let Some((p_buf, p_gens, p_target)) = peer_src
                    && p_gens[gen_base + c] == p_target
                {
                    Self::copy_band_columns(width, dst, &p_buf[start..end], x0, x1);
                    dst_gen[c] = target_gen;
                } else {
                    convert_mask |= 1_u64 << c;
                }
            }
            // Coalesce adjacent chunks needing grey-code conversion into contiguous column
            // spans for longer vector loops and row-repeat deduplication.
            let mut pending = convert_mask;
            while pending != 0 {
                let c0 = pending.trailing_zeros() as usize;
                let mut c1 = c0 + 1;
                while c1 < num_chunks && ((pending >> c1) & 1) != 0 {
                    c1 += 1;
                }
                let span_bits = if c1 - c0 >= 64 {
                    u64::MAX
                } else {
                    ((1_u64 << (c1 - c0)) - 1) << c0
                };
                pending &= !span_bits;
                let x0 = c0 * chunk_width;
                let x1 = (c1 * chunk_width).min(width);
                Self::convert_band_columns(grey, width, dst, lum, x0, x1);
                for slot in &mut dst_gen[c0..c1] {
                    *slot = target_gen;
                }
            }
        };

        materialize(
            now_c,
            ng,
            now_gen,
            &now_lum[start..end],
            None,
            None,
            peer_now,
        );
        if need_before && let Some(bl) = before_lum {
            let same_now = core::ptr::eq(bl.as_ptr(), now_lum.as_ptr()).then_some(&*now_c);
            materialize(
                bef_c,
                bg,
                before_gen,
                &bl[start..end],
                same_now,
                None,
                peer_before,
            );
        }
        if let Some(rl) = ref_lum {
            let same_now = core::ptr::eq(rl.as_ptr(), now_lum.as_ptr()).then_some(&*now_c);
            let same_before = before_lum
                .is_some_and(|bl| core::ptr::eq(rl.as_ptr(), bl.as_ptr()))
                .then_some((&*bef_c, &*bg, before_gen));
            materialize(
                ref_c,
                rg,
                ref_gen,
                &rl[start..end],
                same_now,
                same_before,
                peer_ref,
            );
        }
    }

    /// Materializes `now`, `before` (when distinct), and `reference` grey codes lazily ONLY on
    /// chunks that currently have at least one held pixel, optionally copying already-materialized
    /// chunks from a same-photometry `peer`.
    fn ensure_held_codes(&mut self, peer: Option<&Self>, bands: &Bands) {
        if self.now_lum.is_none() {
            return;
        }
        let num_chunks = self.num_chunks;
        if num_chunks == 0 {
            return;
        }
        self.ensure_u16_planes();
        let now_lum = self.now_lum.as_deref().expect("checked above");
        let chunk_width = self.chunk_width;
        let width = self.width;
        let grey = &self.grey;
        let now_gen = self.now_gen;
        let before_gen = self.before_gen;
        let ref_gen = self.ref_gen;
        let need_before = !self.code_state.before_equals_now();
        let before_lum = self.before_lum.as_deref();
        let ref_lum = self.ref_lum.as_deref();
        let band_held_chunks = &self.band_held_chunks;

        let usable_peer = peer.filter(|p| {
            p.width == width
                && p.num_chunks == num_chunks
                && p.chunk_width == chunk_width
                && p.now.len() == self.now.len()
        });
        let peer_now = Self::peer_plane_for(usable_peer, now_lum);
        let peer_before = before_lum
            .map(Vec::as_slice)
            .and_then(|bl| Self::peer_plane_for(usable_peer, bl));
        let peer_ref = ref_lum
            .map(Vec::as_slice)
            .and_then(|rl| Self::peer_plane_for(usable_peer, rl));

        let jobs = bands
            .of_mut(&mut self.now)
            .zip(bands.of_mut(&mut self.before))
            .zip(bands.of_mut(&mut self.reference))
            .zip(self.now_chunk_gen.chunks_exact_mut(num_chunks))
            .zip(self.before_chunk_gen.chunks_exact_mut(num_chunks))
            .zip(self.ref_chunk_gen.chunks_exact_mut(num_chunks))
            .enumerate()
            .collect();
        bands.run(jobs, |(b, (((((now_c, bef_c), ref_c), ng), bg), rg))| {
            let mask = band_held_chunks.get(b).copied().unwrap_or(0);
            if mask == 0 {
                return;
            }
            Self::materialize_band_held_codes(
                grey,
                width,
                chunk_width,
                num_chunks,
                b,
                mask,
                now_c,
                bef_c,
                ref_c,
                ng,
                bg,
                rg,
                now_gen,
                before_gen,
                ref_gen,
                need_before,
                now_lum,
                before_lum.map(Vec::as_slice),
                ref_lum.map(Vec::as_slice),
                peer_now,
                peer_before,
                peer_ref,
            );
        });
    }

    fn read_codes(
        &mut self,
        frame: Observed<'_>,
        lum_arc: Option<&Arc<Vec<u32>>>,
        peer: Option<&Self>,
        bands: &Bands,
    ) {
        self.materialize_shared_codes_to_u16();
        self.ensure_u16_planes();
        if let Some(arc) = lum_arc {
            core::mem::swap(&mut self.before, &mut self.now);
            core::mem::swap(&mut self.before_lum, &mut self.now_lum);
            core::mem::swap(&mut self.before_gen, &mut self.now_gen);
            core::mem::swap(&mut self.before_chunk_gen, &mut self.now_chunk_gen);
            self.gen_counter += 1;
            self.now_gen = self.gen_counter;
            self.now_lum = Some(Arc::clone(arc));
            if self.code_state.has_codes() {
                self.code_state = CodeState::Distinct;
            } else {
                self.before_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.before_gen = self.gen_counter;
                self.ref_lum = Some(Arc::clone(arc));
                self.gen_counter += 1;
                self.ref_gen = self.gen_counter;
                self.reference_at = frame.number;
                self.code_state = CodeState::RepeatPending;
            }
            self.ensure_held_codes(peer, bands);
            return;
        }
        // Eager fallback when no owned `Arc<Vec<u32>>` is provided (e.g. unit tests).
        if self.now_lum.is_some() {
            let full_chunk_mask = if self.num_chunks >= 64 {
                u64::MAX
            } else {
                (1_u64 << self.num_chunks) - 1
            };
            let saved_chunks = self.band_held_chunks.clone();
            self.band_held_chunks.fill(full_chunk_mask);
            self.ensure_held_codes(peer, bands);
            self.band_held_chunks = saved_chunks;
            self.now_lum = None;
            self.before_lum = None;
            self.ref_lum = None;
        }
        core::mem::swap(&mut self.before, &mut self.now);
        let grey = &self.grey;
        let width = self.width;
        let jobs = bands
            .of_mut(&mut self.now)
            .zip(bands.of(frame.luminance))
            .collect();
        bands.run(jobs, |(codes, luminance)| {
            Self::convert_band_codes(grey, width, codes, luminance);
        });
        if self.code_state.has_codes() {
            self.code_state = CodeState::Distinct;
        } else {
            // Nothing was held at the frame before: no pixel changed since.
            self.before.copy_from_slice(&self.now);
            self.code_state = CodeState::RepeatPending;
            self.reference.copy_from_slice(&self.now);
            self.reference_at = frame.number;
        }
    }

    /// Makes the frame the reference frame once the reference has left the turn memory. The
    /// frame was read against the old reference first, so a jump at this frame shows.
    /// Returns whether the reference was renewed.
    fn renew_reference(&mut self, frame: Observed<'_>) -> bool {
        if self.reference_at < frame.memory_from {
            if self.now_codes.is_some() {
                self.ref_codes = self.now_codes.clone();
            } else if self.now_lum.is_some() {
                self.ref_lum = self.now_lum.clone();
                self.gen_counter += 1;
                self.ref_gen = self.gen_counter;
            } else {
                self.ensure_u16_planes();
                self.reference.copy_from_slice(&self.now);
            }
            self.reference_at = frame.number;
            true
        } else {
            false
        }
    }

    /// Sums the edges along rows and columns and the stripes of every tile.
    #[expect(
        clippy::too_many_lines,
        reason = "dispatches u8/u16 shared or fallback grey-code planes to parallel row/column summation"
    )]
    fn sum(&mut self, bands: &Bands) {
        let tiles = self.tiles;
        let width = self.width;
        let height = self.held.len() / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        self.row_parts.resize_with(num_bands, || (0, Vec::new()));
        let has_vertical = self.held_col_vertical_edges.iter().any(|&w| w != 0);
        if has_vertical {
            self.col_parts.resize_with(tiles.columns, Vec::new);
        }
        let before_equals_now = self.code_state.before_equals_now();
        let has_shared = self.now_codes.is_some()
            && self.ref_codes.is_some()
            && (before_equals_now || self.before_codes.is_some());
        let shared_compatible = if has_shared {
            let now_d = &self.now_codes.as_ref().expect("checked").data;
            let bef_d = if before_equals_now {
                now_d
            } else {
                &self.before_codes.as_ref().expect("checked").data
            };
            let ref_d = &self.ref_codes.as_ref().expect("checked").data;
            matches!(
                (now_d, bef_d, ref_d),
                (GreyCodeBuf::U8(_), GreyCodeBuf::U8(_), GreyCodeBuf::U8(_))
                    | (
                        GreyCodeBuf::U16(_),
                        GreyCodeBuf::U16(_),
                        GreyCodeBuf::U16(_)
                    )
            )
        } else {
            false
        };
        if !shared_compatible {
            self.materialize_shared_codes_to_u16();
            self.ensure_u16_planes();
        }
        let grey = &self.grey;
        let col_tile = &self.col_tile;
        let row_tile = &self.row_tile;
        let col_vert = &self.held_col_vertical_edges;
        let band_any_held = self.band_any_held;
        let tile_any_held = self.tile_any_held.as_slice();
        let row_parts = &mut self.row_parts;
        let col_parts = &mut self.col_parts;
        let (active_rows, active_cols) = if shared_compatible {
            let now_d = &self.now_codes.as_ref().expect("checked").data;
            let bef_d = if before_equals_now {
                now_d
            } else {
                &self.before_codes.as_ref().expect("checked").data
            };
            let ref_d = &self.ref_codes.as_ref().expect("checked").data;
            match (now_d, bef_d, ref_d) {
                (GreyCodeBuf::U8(now), GreyCodeBuf::U8(before), GreyCodeBuf::U8(reference)) => {
                    let read = Read {
                        held: &self.held,
                        now,
                        before,
                        reference,
                    };
                    sum_planes_into(
                        read,
                        tiles,
                        width,
                        height,
                        grey,
                        col_tile,
                        row_tile,
                        before_equals_now,
                        band_any_held,
                        tile_any_held,
                        has_vertical,
                        col_vert,
                        row_parts,
                        col_parts,
                        bands,
                        true,
                    )
                }
                (GreyCodeBuf::U16(now), GreyCodeBuf::U16(before), GreyCodeBuf::U16(reference)) => {
                    let read = Read {
                        held: &self.held,
                        now,
                        before,
                        reference,
                    };
                    sum_planes_into(
                        read,
                        tiles,
                        width,
                        height,
                        grey,
                        col_tile,
                        row_tile,
                        before_equals_now,
                        band_any_held,
                        tile_any_held,
                        has_vertical,
                        col_vert,
                        row_parts,
                        col_parts,
                        bands,
                        true,
                    )
                }
                _ => unreachable!("checked above"),
            }
        } else {
            let read = Read {
                held: &self.held,
                now: &self.now,
                before: if before_equals_now {
                    &self.now
                } else {
                    &self.before
                },
                reference: &self.reference,
            };
            sum_planes_into(
                read,
                tiles,
                width,
                height,
                grey,
                col_tile,
                row_tile,
                before_equals_now,
                band_any_held,
                tile_any_held,
                has_vertical,
                col_vert,
                row_parts,
                col_parts,
                bands,
                true,
            )
        };
        for &tile in &self.active_tiles {
            self.sums[tile] = Sums::default();
        }
        self.active_tiles.clear();
        self.active_rows.fill(false);
        let mut min_r = usize::MAX;
        let mut max_r = 0_usize;
        let mut min_c = usize::MAX;
        let mut max_c = 0_usize;
        for ((first, part), active) in self.row_parts.iter().zip(active_rows) {
            if !active {
                continue;
            }
            for (offset, part) in part.iter().enumerate() {
                if part.stripes[0].pixels == 0 && part.stripes[1].pixels == 0 {
                    continue;
                }
                let tile = *first + offset;
                let dst = &mut self.sums[tile];
                let was_empty = dst.stripes[0].pixels == 0 && dst.stripes[1].pixels == 0;
                dst.add(part);
                if was_empty {
                    self.active_tiles.push(tile);
                    let r = tile / tiles.columns;
                    let c = tile % tiles.columns;
                    self.active_rows[r] = true;
                    min_r = min_r.min(r);
                    max_r = max_r.max(r);
                    min_c = min_c.min(c);
                    max_c = max_c.max(c);
                }
            }
        }
        self.active_row_bounds = (min_r, max_r);
        self.active_col_bounds = (min_c, max_c);
        for tile_column in active_cols.into_iter().flatten() {
            let part = &self.col_parts[tile_column];
            for (tile_row, part) in part.iter().enumerate() {
                if part[0].pixels == 0 && part[1].pixels == 0 {
                    continue;
                }
                let sums = &mut self.sums[tile_row * tiles.columns + tile_column];
                debug_assert!(
                    sums.stripes[0].pixels != 0 || sums.stripes[1].pixels != 0,
                    "vertical edge tile must already contain held pixels"
                );
                for (edges, part) in sums.edges[1].iter_mut().zip(part) {
                    edges.add(part);
                }
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "runs generic u8/u16 row-band and column-tile passes concurrently on the pool"
)]
fn sum_planes_into<C: Code>(
    read: Read<'_, C>,
    tiles: Tiles,
    width: usize,
    height: usize,
    grey: &GreyCodes,
    col_tile: &[usize],
    row_tile: &[usize],
    before_equals_now: bool,
    band_any_held: [u64; 2],
    tile_any_held: &[u64],
    has_vertical: bool,
    col_vert: &[u64],
    row_parts: &mut [(usize, Vec<Sums>)],
    col_parts: &mut [Vec<[Edges; KINDS]>],
    bands: &Bands,
    may_use_avx2: bool,
) -> (Vec<bool>, Vec<Option<usize>>) {
    #[cfg(target_arch = "x86_64")]
    if let Some(read) = C::bytes(read)
        && tiles.side <= edges::COLUMNS
        && may_use_avx2
        && let Some(avx2) = crate::simd::avx2()
    {
        let codes = ByteCodes {
            read,
            tiles,
            width,
            height,
            tile_any_held,
        };
        return bands.join(
            || codes.sum_rows(avx2, grey, band_any_held, row_parts, bands),
            || {
                if has_vertical {
                    codes.sum_columns(avx2, col_vert, col_parts, bands)
                } else {
                    Vec::new()
                }
            },
        );
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = (may_use_avx2, C::bytes(read));
    // Run the independent row-band and column-tile passes concurrently on the pool.
    bands.join(
        || {
            sum_rows_into(
                read,
                tiles,
                width,
                height,
                grey,
                col_tile,
                row_tile,
                before_equals_now,
                band_any_held,
                tile_any_held,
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
                    before_equals_now,
                    tile_any_held,
                    col_vert,
                    col_parts,
                    bands,
                )
            } else {
                Vec::new()
            }
        },
    )
}

/// The planes of 8-bit code values, and how they are cut into tiles, for the sums with AVX2.
#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy)]
struct ByteCodes<'a> {
    read: Read<'a, u8>,
    tiles: Tiles,
    width: usize,
    height: usize,
    tile_any_held: &'a [u64],
}

#[cfg(target_arch = "x86_64")]
impl ByteCodes<'_> {
    /// As [`sum_rows_into`].
    fn sum_rows(
        self,
        avx2: crate::simd::Avx2,
        grey: &GreyCodes,
        band_any_held: [u64; 2],
        row_parts: &mut [(usize, Vec<Sums>)],
        bands: &Bands,
    ) -> Vec<bool> {
        let Self {
            tiles,
            width,
            height,
            tile_any_held,
            ..
        } = self;
        let mut levels = [0; 256];
        for (level, &of_code) in levels.iter_mut().zip(&grey.levels) {
            *level = of_code;
        }
        let jobs: Vec<_> = row_parts.iter_mut().enumerate().collect();
        bands.run_scratch(
            jobs,
            edges::RowSums::default,
            |scratch, (band, (first, sums))| {
                if band < 128 && ((band_any_held[band >> 6] >> (band & 63)) & 1) == 0 {
                    return false;
                }
                let first_row = Bands::first_row(band);
                let rows = first_row..(first_row + BAND_ROWS).min(height);
                let reached = tiles.of_rows(first_row, rows.len());
                if !reached.clone().any(|tile| tile_held(tile_any_held, tile)) {
                    return false;
                }
                *first = reached.start;
                sums.clear();
                sums.resize(reached.len(), Sums::default());
                let sums = (reached.start, sums.as_mut_slice());
                edges::sum_rows(
                    avx2,
                    self.read,
                    tiles,
                    width,
                    rows,
                    &levels,
                    tile_any_held,
                    sums,
                    scratch,
                );
                true
            },
        )
    }

    /// As [`sum_columns_into`].
    fn sum_columns(
        self,
        avx2: crate::simd::Avx2,
        col_vert: &[u64],
        col_parts: &mut [Vec<[Edges; KINDS]>],
        bands: &Bands,
    ) -> Vec<Option<usize>> {
        let Self {
            tiles,
            width,
            height,
            tile_any_held,
            ..
        } = self;
        let wanted = |column: usize| (col_vert[column >> 6] >> (column & 63)) & 1 != 0;
        let together = edges::COLUMNS / tiles.side;
        let jobs: Vec<_> = (0..tiles.columns)
            .step_by(together)
            .map(|first| first..(first + together).min(tiles.columns))
            .zip(col_parts.chunks_mut(together))
            .filter(|(group, _)| group.clone().any(wanted))
            .collect();
        bands.run_scratch(
            jobs,
            edges::ColumnSums::default,
            |scratch, (group, sums)| {
                for sums in &mut *sums {
                    sums.clear();
                    sums.resize(tiles.rows, [Edges::default(); KINDS]);
                }
                edges::sum_columns(
                    avx2,
                    self.read,
                    tiles,
                    (width, height),
                    group,
                    tile_any_held,
                    sums,
                    scratch,
                );
            },
        );
        (0..tiles.columns)
            .filter(|&column| wanted(column))
            .map(Some)
            .collect()
    }
}

/// Collects maximal contiguous active tile-column spans `[tc0..tc1)` for tile-row `ty`.
fn collect_active_tile_spans(
    tile_any_held: &[u64],
    tile_row_base: usize,
    tile_cols: usize,
    spans: &mut Vec<(usize, usize)>,
) {
    spans.clear();
    let mut tc = 0;
    while tc < tile_cols {
        let t = tile_row_base + tc;
        if !tile_held(tile_any_held, t) {
            let bit = t & 63;
            let rem = tile_any_held[t >> 6] >> bit;
            if rem == 0 {
                tc += 64 - bit;
            } else {
                tc += rem.trailing_zeros() as usize;
            }
            continue;
        }
        let start = tc;
        tc += 1;
        while tc < tile_cols && tile_held(tile_any_held, tile_row_base + tc) {
            tc += 1;
        }
        spans.push((start, tc));
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "tile_any_held-pruned row-band stillness summation with maximal contiguous tile spans"
)]
fn sum_rows_into<C: Code>(
    read: Read<'_, C>,
    tiles: Tiles,
    width: usize,
    height: usize,
    grey: &GreyCodes,
    col_tile: &[usize],
    row_tile: &[usize],
    before_equals_now: bool,
    band_any_held: [u64; 2],
    tile_any_held: &[u64],
    row_parts: &mut [(usize, Vec<Sums>)],
    bands: &Bands,
) -> Vec<bool> {
    let jobs: Vec<_> = row_parts.iter_mut().enumerate().collect();
    bands.run_scratch(
        jobs,
        || (vec![Sums::default(); tiles.columns], Vec::new()),
        |(row_sums, spans), (band, (first_out, part))| {
            if band < 128 && ((band_any_held[band >> 6] >> (band & 63)) & 1) == 0 {
                return false;
            }
            let rows = Bands::first_row(band)..(Bands::first_row(band) + BAND_ROWS).min(height);
            let first = tiles.of(0, rows.start);
            let last_tile = tiles.of(width - 1, rows.end - 1);
            if !(first..=last_tile).any(|t| tile_held(tile_any_held, t)) {
                return false;
            }
            if row_sums.len() != tiles.columns {
                row_sums.resize(tiles.columns, Sums::default());
            }
            *first_out = first;
            let need = last_tile + 1 - first;
            part.resize(need, Sums::default());
            part.fill(Sums::default());
            let mut cur_ty: Option<usize> = None;
            let mut prev_row_start: Option<usize> = None;
            let mut row_has_held = false;
            for row in rows {
                let ty = row_tile[row];
                if cur_ty != Some(ty) {
                    cur_ty = Some(ty);
                    prev_row_start = None;
                    row_has_held = false;
                    collect_active_tile_spans(
                        tile_any_held,
                        ty * tiles.columns,
                        tiles.columns,
                        spans,
                    );
                }
                if spans.is_empty() {
                    continue;
                }
                let row_tile_offset = ty * tiles.columns - first;
                let row_start = row * width;
                let held_row = &read.held[row_start..row_start + width];
                let same_as_prev = prev_row_start.is_some_and(|prev| {
                    spans.iter().all(|&(tc0, tc1)| {
                        let x0 = tc0 * tiles.side;
                        let x1 = (tc1 * tiles.side).min(width);
                        read.held[prev + x0..prev + x1] == held_row[x0..x1]
                            && (!row_has_held
                                || (read.now[prev + x0..prev + x1]
                                    == read.now[row_start + x0..row_start + x1]
                                    && (before_equals_now
                                        || read.before[prev + x0..prev + x1]
                                            == read.before[row_start + x0..row_start + x1])
                                    && read.reference[prev + x0..prev + x1]
                                        == read.reference[row_start + x0..row_start + x1]))
                    })
                });
                if !same_as_prev {
                    row_has_held = false;
                    for &(tc0, tc1) in spans.iter() {
                        row_sums[tc0..tc1].fill(Sums::default());
                        let x0 = tc0 * tiles.side;
                        let x1 = (tc1 * tiles.side).min(width);
                        let mut span_has_held = false;
                        if before_equals_now {
                            for column in x0..x1 {
                                let h = held_row[column];
                                if h == 0 {
                                    continue;
                                }
                                span_has_held = true;
                                let light = usize::from(h & LIGHT != 0);
                                row_sums[col_tile[column]].stripes[light].pixels += 1;
                            }
                        } else {
                            let now_row = &read.now[row_start..row_start + width];
                            let before_row = &read.before[row_start..row_start + width];
                            for column in x0..x1 {
                                let h = held_row[column];
                                if h == 0 {
                                    continue;
                                }
                                span_has_held = true;
                                let light = usize::from(h & LIGHT != 0);
                                let stripes = &mut row_sums[col_tile[column]].stripes[light];
                                stripes.changed += grey.level(now_row[column].into())
                                    - grey.level(before_row[column].into());
                                stripes.pixels += 1;
                            }
                        }
                        if span_has_held {
                            row_has_held = true;
                            let line = Line {
                                first: row_start + x0,
                                stride: 1,
                                length: x1 - x0,
                            };
                            read.edges_along_indexed(line, |dx, rising, moved, share, jumped| {
                                row_sums[col_tile[x0 + dx]].edges[0][usize::from(rising)]
                                    .add(&Edges::of_pixel(moved, share, jumped));
                            });
                        }
                    }
                    prev_row_start = Some(row_start);
                }
                if row_has_held {
                    for &(tc0, tc1) in spans.iter() {
                        for tc in tc0..tc1 {
                            part[row_tile_offset + tc].add(&row_sums[tc]);
                        }
                    }
                }
            }
            true
        },
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "read planes, geometry, row tile lookup, repeat flag, tile_any_held/col_vert bitsets, reusable column outputs and pool"
)]
fn sum_columns_into<C: Code>(
    read: Read<'_, C>,
    tiles: Tiles,
    width: usize,
    height: usize,
    row_tile: &[usize],
    before_equals_now: bool,
    tile_any_held: &[u64],
    col_vert: &[u64],
    col_parts: &mut [Vec<[Edges; KINDS]>],
    bands: &Bands,
) -> Vec<Option<usize>> {
    let jobs: Vec<_> = col_parts
        .iter_mut()
        .enumerate()
        .filter(|&(tc, _)| ((col_vert[tc >> 6] >> (tc & 63)) & 1) != 0)
        .collect();
    // Gather each active tile-column's columns in row order into reusable worker buffers
    // so all 4 planes (`held`, `now`, `before`, `reference`) hit L1/L2 cache.
    bands.run_scratch(
        jobs,
        || {
            (
                ColumnBuffers::<C>::default(),
                vec![[Edges::default(); KINDS]; tiles.rows],
            )
        },
        |(bufs, col_edges), (tile_column, part)| {
            let col_start = tile_column * tiles.side;
            let count = ((tile_column + 1) * tiles.side).min(width) - col_start;
            let (col_has_held, need) = bufs.gather(
                read,
                tiles,
                width,
                height,
                tile_column,
                col_start,
                count,
                before_equals_now,
                tile_any_held,
            )?;
            if col_edges.len() != tiles.rows {
                col_edges.resize(tiles.rows, [Edges::default(); KINDS]);
            }
            part.resize(tiles.rows, [Edges::default(); KINDS]);
            part.fill([Edges::default(); KINDS]);
            let held_slice = &bufs.held[..need];
            let now_slice = &bufs.now[..need];
            let ref_slice = &bufs.reference[..need];
            let before_read: &[C] = if before_equals_now {
                now_slice
            } else {
                &bufs.before[..need]
            };
            let active_rows = bufs.active_rows.as_slice();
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
                let cur_base = k * height;
                let same_as_prev = prev_k.is_some_and(|pk| {
                    let prev_base = pk * height;
                    active_rows.iter().all(|&ty| {
                        let r0 = ty * tiles.side;
                        let r1 = (r0 + tiles.side).min(height);
                        let prev = prev_base + r0..prev_base + r1;
                        let cur = cur_base + r0..cur_base + r1;
                        held_slice[prev.clone()] == held_slice[cur.clone()]
                            && now_slice[prev.clone()] == now_slice[cur.clone()]
                            && (before_equals_now
                                || before_read[prev.clone()] == before_read[cur.clone()])
                            && ref_slice[prev] == ref_slice[cur]
                    })
                });
                if !same_as_prev {
                    col_edges.fill([Edges::default(); KINDS]);
                    let line = Line {
                        first: cur_base,
                        stride: 1,
                        length: height,
                    };
                    col_read.edges_along_indexed(line, |row, rising, moved, share, jumped| {
                        col_edges[row_tile[row]][usize::from(rising)]
                            .add(&Edges::of_pixel(moved, share, jumped));
                    });
                    prev_k = Some(k);
                }
                for &ty in active_rows {
                    for (d, s) in part[ty].iter_mut().zip(&col_edges[ty]) {
                        d.add(s);
                    }
                }
            }
            Some(tile_column)
        },
    )
}

impl Stillness {
    /// Sums the tiles within [`REACH`] of every active tile via a two-pass separable
    /// sliding window restricted to the bounding box of active tiles.
    fn sum_around(&mut self) {
        let (columns, rows) = (self.tiles.columns, self.tiles.rows);
        if columns == 0 || rows == 0 || self.active_tiles.is_empty() {
            return;
        }
        let (r_min, r_max) = self.active_row_bounds;
        let (c_min, c_max) = self.active_col_bounds;
        let sums = &self.sums;
        for row in r_min..=r_max {
            if !self.active_rows[row] {
                continue;
            }
            let src = &sums[row * columns..(row + 1) * columns];
            let dst = &mut self.horiz_around[row * columns..(row + 1) * columns];
            let mut acc = Around::default();
            for s in &src[c_min..=(c_min + REACH).min(c_max)] {
                acc.add_sums(s);
            }
            for col in c_min..=c_max {
                dst[col] = acc;
                if col >= c_min + REACH {
                    acc.sub_sums(&src[col - REACH]);
                }
                if col + REACH < c_max {
                    acc.add_sums(&src[col + REACH + 1]);
                }
            }
        }
        let span = c_max - c_min + 1;
        if self.col_acc.len() < span {
            self.col_acc.resize(span, Around::default());
        }
        let col_acc = &mut self.col_acc[..span];
        col_acc.fill(Around::default());
        for row in r_min..=(r_min + REACH).min(r_max) {
            if !self.active_rows[row] {
                continue;
            }
            let src = &self.horiz_around[row * columns + c_min..row * columns + c_min + span];
            for (acc, s) in col_acc.iter_mut().zip(src) {
                acc.add_around(s);
            }
        }
        for row in r_min..=r_max {
            if self.active_rows[row] {
                self.around[row * columns + c_min..row * columns + c_min + span]
                    .copy_from_slice(col_acc);
            }
            if row >= r_min + REACH && self.active_rows[row - REACH] {
                let leaving = &self.horiz_around
                    [(row - REACH) * columns + c_min..(row - REACH) * columns + c_min + span];
                for (acc, s) in col_acc.iter_mut().zip(leaving) {
                    acc.sub_around(s);
                }
            }
            if row + REACH < r_max && self.active_rows[row + REACH + 1] {
                let entering = &self.horiz_around[(row + REACH + 1) * columns + c_min
                    ..(row + REACH + 1) * columns + c_min + span];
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
        for &tile in &self.active_tiles {
            let (own, around) = (&self.sums[tile], &self.around[tile]);
            let before = before.map_or_default(|entries| entries[tile]);
            entries[tile] = compute_tile_entry(own, around, before);
        }
        if self.skipped_frames {
            self.alt_traces.clear();
            for &tile in &self.active_tiles {
                let around_sums = &self.around[tile].sums;
                let a0 = axis(around_sums, 0);
                let a1 = axis(around_sums, 1);
                if a0 != a1 {
                    let primary_axis = usize::from(entries[tile].axis);
                    let alt_before_axis = u8::from(a0 == primary_axis);
                    let alt_before = Entry {
                        axis: alt_before_axis,
                        known: [Known::Absent; SERIES],
                        at: [0; SERIES],
                    };
                    let alt_entry =
                        compute_tile_entry(&self.sums[tile], &self.around[tile], alt_before);
                    debug_assert_ne!(alt_entry.axis, entries[tile].axis);
                    self.alt_traces.push(AltTileTrace {
                        tile,
                        entries: VecDeque::from([(number, alt_entry)]),
                    });
                }
            }
            self.skipped_frames = false;
        } else if !self.alt_traces.is_empty() {
            let sums = &self.sums;
            let around = &self.around;
            self.alt_traces.retain_mut(|tr| {
                if entries[tr.tile].axis == NO_AXIS || tr.entries.is_empty() {
                    return false;
                }
                let prev_alt = tr.entries.back().map_or_else(Entry::default, |&(_, e)| e);
                let alt_entry = compute_tile_entry(&sums[tr.tile], &around[tr.tile], prev_alt);
                tr.entries.push_back((number, alt_entry));
                true
            });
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

/// Computes the series [`Entry`] of one active tile from its `own` sums, `around` sums, and
/// previous-frame `before` entry. Shared by primary `keep()` and sparse `alt_traces`.
fn compute_tile_entry(own: &Sums, around: &Around, before: Entry) -> Entry {
    let mut entry = Entry::default();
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
        let step = step
            .map(|step| i32::try_from(step.clamp(-LARGEST_STEP, LARGEST_STEP)).expect("clamped"));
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
    let place = if enough {
        edges[0]
            .step()
            .zip(edges[1].step())
            .map(|(falling, rising)| i64::midpoint(falling, rising))
    } else {
        None
    };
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
    entry
}

/// Floors for the five stillness series given `least_change`.
const fn series_floors(least_change: i64) -> [i64; SERIES] {
    [
        OWN_PLACE,
        OWN_PLACE,
        least_change,
        AROUND_PLACE,
        least_change,
    ]
}

/// Whether each series of one tile stayed within its floor since the tile last had nothing
/// to measure, evaluated over `entries` yielded newest-first.
fn stayed_within_all_entries<'a>(
    entries: impl Iterator<Item = &'a Entry>,
    newest: Entry,
    floors: [i64; SERIES],
) -> [bool; SERIES] {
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
    for entry in entries {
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

/// Whether each series of `tile` stayed within its floor since the tile last had nothing
/// to measure, over the frames kept — evaluated in one pass over the frame history.
#[cfg(test)]
fn stayed_within_all(
    frames: &VecDeque<Kept>,
    tile: usize,
    floors: [i64; SERIES],
) -> [bool; SERIES] {
    let newest = frames.back().expect("a frame was kept").tiles[tile];
    stayed_within_all_entries(
        frames.iter().rev().map(|kept| &kept.tiles[tile]),
        newest,
        floors,
    )
}

/// Chunk size (in tiles) for frame-outer [`Stillness::show`] evaluation (~32 Rayon tasks at 1080p,
/// keeping per-chunk active tile state inside L1D while reading contiguous `Entry` cache lines).
const SHOW_CHUNK_TILES: usize = 256;

#[derive(Clone, Copy)]
struct ShowTileTrack {
    offset: u16,
    axis: u8,
    active: u8,
    undecided: u8,
    low: [i32; SERIES],
    high: [i32; SERIES],
}

impl ShowTileTrack {
    #[inline]
    fn finalize(self, out: &mut [bool; SERIES], floors: [i64; SERIES]) {
        let mut act = self.active;
        while act != 0 {
            let series = act.trailing_zeros() as usize;
            act &= act - 1;
            out[series] =
                i64::from(self.high[series]) - i64::from(self.low[series]) < floors[series];
        }
    }
}

/// Evaluates `within` for `base..base + chunk.len()` with `frames.iter().rev()` as the outer loop
/// and active tiles in the chunk as the inner loop, breaking early once all tiles settle.
#[expect(
    clippy::cast_possible_truncation,
    reason = "chunk.len() <= SHOW_CHUNK_TILES (256), so offset fits u16"
)]
fn show_chunk_frame_outer(
    frames: &VecDeque<Kept>,
    newest: &[Entry],
    base: usize,
    chunk: &mut [[bool; SERIES]],
    floors: [i64; SERIES],
) {
    debug_assert!(chunk.len() <= SHOW_CHUNK_TILES);
    let mut tracks = [ShowTileTrack {
        offset: 0,
        axis: 0,
        active: 0,
        undecided: 0,
        low: [i32::MAX; SERIES],
        high: [i32::MIN; SERIES],
    }; SHOW_CHUNK_TILES];
    let mut live_len = 0_usize;
    let newest_slice = &newest[base..base + chunk.len()];
    for (offset, (out, entry)) in chunk.iter_mut().zip(newest_slice).enumerate() {
        if entry.axis == NO_AXIS {
            *out = [false; SERIES];
            continue;
        }
        let mut result = [false; SERIES];
        let mut active = 0_u8;
        for (series, slot) in result.iter_mut().enumerate() {
            match entry.known[series] {
                Known::Absent => *slot = series < OWN_DIFFERENCE,
                Known::Unmeasured | Known::Jumped => {}
                Known::Value => active |= 1 << series,
            }
        }
        *out = result;
        if active != 0 {
            tracks[live_len] = ShowTileTrack {
                offset: offset as u16,
                axis: entry.axis,
                active,
                undecided: active,
                low: [i32::MAX; SERIES],
                high: [i32::MIN; SERIES],
            };
            live_len += 1;
        }
    }
    if live_len == 0 {
        return;
    }
    for kept in frames.iter().rev() {
        let slice = &kept.tiles[base..base + chunk.len()];
        let mut next_len = 0_usize;
        for i in 0..live_len {
            let mut tr = tracks[i];
            let entry = &slice[usize::from(tr.offset)];
            let same_axis = entry.axis == tr.axis;
            let mut bits = tr.undecided;
            while bits != 0 {
                let series = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                match entry.known[series] {
                    Known::Absent => tr.undecided &= !(1 << series),
                    Known::Value if same_axis => {
                        tr.low[series] = tr.low[series].min(entry.at[series]);
                        tr.high[series] = tr.high[series].max(entry.at[series]);
                        if i64::from(tr.high[series]) - i64::from(tr.low[series]) >= floors[series]
                        {
                            tr.undecided &= !(1 << series);
                            tr.active &= !(1 << series);
                        }
                    }
                    _ => {
                        tr.undecided &= !(1 << series);
                        tr.active &= !(1 << series);
                    }
                }
            }
            if tr.undecided == 0 {
                tr.finalize(&mut chunk[usize::from(tr.offset)], floors);
            } else {
                tracks[next_len] = tr;
                next_len += 1;
            }
        }
        live_len = next_len;
        if live_len == 0 {
            return;
        }
    }
    for tr in &tracks[..live_len] {
        tr.finalize(&mut chunk[usize::from(tr.offset)], floors);
    }
}

impl Stillness {
    /// Shows which tiles are still at the newest frame kept.
    fn show(&mut self, least_change: i64, bands: &Bands) {
        let floors = series_floors(least_change);
        let mut within = core::mem::take(&mut self.within);
        let newest = &self.frames.back().expect("a frame was kept").tiles;
        let frames = &self.frames;
        let jobs = within.chunks_mut(SHOW_CHUNK_TILES).enumerate().collect();
        bands.run(jobs, |(chunk_index, chunk)| {
            let base = chunk_index * SHOW_CHUNK_TILES;
            show_chunk_frame_outer(frames, newest, base, chunk, floors);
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
        self.check_alt_traces(floors);
    }

    /// Exact joint-neighbor monotone check over sparse `alt_traces`: proves that `self.still` is
    /// invariant across all `2^k` combinations of `{primary, alt}` initial-axis hypotheses at
    /// `k0`, or sets `self.skip_ambiguous = true` to trigger a safe non-skipping retry.
    fn check_alt_traces(&mut self, floors: [i64; SERIES]) {
        if self.alt_traces.is_empty() || self.skip_ambiguous {
            return;
        }
        let Some(newest) = self.frames.back().map(|kept| kept.tiles.as_slice()) else {
            return;
        };
        let within = &self.within;
        let mut diffs: Vec<(usize, [bool; SERIES], [bool; SERIES])> = Vec::new();
        for tr in &self.alt_traces {
            if newest[tr.tile].axis == NO_AXIS {
                continue;
            }
            let Some(&(_, newest_alt)) = tr.entries.back() else {
                continue;
            };
            let within_alt = stayed_within_all_entries(
                tr.entries.iter().rev().map(|(_, e)| e),
                newest_alt,
                floors,
            );
            let w_prim = within[tr.tile];
            if within_alt != w_prim {
                let mut w_min = [false; SERIES];
                let mut w_max = [false; SERIES];
                for s in 0..SERIES {
                    w_min[s] = w_prim[s] && within_alt[s];
                    w_max[s] = w_prim[s] || within_alt[s];
                }
                diffs.push((tr.tile, w_min, w_max));
            }
        }
        if diffs.is_empty() {
            return;
        }
        diffs.sort_unstable_by_key(|&(tile, _, _)| tile);
        let lookup_min = |t: usize| -> [bool; SERIES] {
            diffs
                .binary_search_by_key(&t, |&(tile, _, _)| tile)
                .map_or(within[t], |idx| diffs[idx].1)
        };
        let lookup_max = |t: usize| -> [bool; SERIES] {
            diffs
                .binary_search_by_key(&t, |&(tile, _, _)| tile)
                .map_or(within[t], |idx| diffs[idx].2)
        };
        let eval_still = |u: usize, get: &dyn Fn(usize) -> [bool; SERIES]| -> Still {
            let wu = get(u);
            let mut in_place = wu[AROUND_PLACE_SERIES] && wu[..KINDS].iter().all(|&b| b);
            let mut unchanged = in_place && wu[AROUND_DIFFERENCE] && wu[OWN_DIFFERENCE];
            if in_place {
                for (_, near) in self.tiles.neighbours(u) {
                    if newest[near].axis == NO_AXIS {
                        continue;
                    }
                    let wn = get(near);
                    if !wn[..KINDS].iter().all(|&b| b) {
                        in_place = false;
                        unchanged = false;
                        break;
                    }
                    if !wn[OWN_DIFFERENCE] {
                        unchanged = false;
                    }
                }
            }
            Still {
                in_place,
                unchanged,
            }
        };
        let mut affected: Vec<usize> = Vec::with_capacity(diffs.len() * 9);
        for &(tile, _, _) in &diffs {
            affected.push(tile);
            for (_, near) in self.tiles.neighbours(tile) {
                if newest[near].axis != NO_AXIS {
                    affected.push(near);
                }
            }
        }
        affected.sort_unstable();
        affected.dedup();
        for u in affected {
            let s_min = eval_still(u, &lookup_min);
            let s_max = eval_still(u, &lookup_max);
            if s_min != s_max {
                self.skip_ambiguous = true;
                return;
            }
        }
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
                PhotometricModel::Gamma28,
                PhotometricModel::PngGamma(crate::colour::PngGamma::new(55_556).expect("a gamma")),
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

    #[test]
    fn lazy_arc_repeat_frames_match_eager_stillness() {
        use std::sync::Arc;

        const SIDE: usize = 80;
        let tiles = Tiles::new(8, SIDE, SIDE);
        let bands = Bands::new(SIDE);
        let mut eager = Stillness::new(tiles, SIDE, SIDE * SIDE, grey());
        let mut lazy = Stillness::new(tiles, SIDE, SIDE * SIDE, grey());
        let mut last = vec![0; SIDE * SIDE];
        let mut prev_lum: Option<Vec<u32>> = None;
        let mut prev_arc: Option<Arc<Vec<u32>>> = None;

        for number in 1..=60_u32 {
            // Mirror issue 205: edge samples trade code values across the middle every 15 frames
            // with repeated frames in between, plus a one-frame stripe ripple at frame 45.
            let later = (number - 1) % 30 >= 15;
            let ripple = number == 45;
            let mapped = number != 45;
            let map: Vec<MapPixel> = (0..SIDE * SIDE)
                .map(|pixel| {
                    let (column, row) = (pixel % SIDE, pixel / SIDE);
                    // Bring the bottom band in only from frame 16 on (when luminance also
                    // changes) to exercise lazy band growth without violating `same_luminance`.
                    if mapped && (number >= 16 || row < 64) {
                        let along = u8::try_from(column % 4).expect("0 to 3");
                        MapPixel::on_stripe(column % 8 < 4, along, 3 - along)
                    } else {
                        MapPixel::default()
                    }
                })
                .collect();
            let luminance: Vec<u32> = (0..SIDE * SIDE)
                .map(|pixel| {
                    let (column, row) = (pixel % SIDE, pixel / SIDE);
                    let code = if number < 16 && row >= 64 {
                        128_u32
                    } else {
                        match (column % 8, later) {
                            (0, true) | (4, false) => 120_u32,
                            (0 | 1, false) | (3 | 4, true) => 160,
                            (2, _) if ripple => 185,
                            (1..=3, _) => 200,
                            _ => 40,
                        }
                    };
                    code * code * 200
                })
                .collect();
            let same_lum = prev_lum.as_deref() == Some(luminance.as_slice());
            let arc = if same_lum {
                Arc::clone(prev_arc.as_ref().expect("previous arc"))
            } else {
                prev_lum = Some(luminance.clone());
                let arc = Arc::new(luminance.clone());
                prev_arc = Some(Arc::clone(&arc));
                arc
            };
            for (last, map) in last.iter_mut().zip(&map) {
                if map.pairs != 0 {
                    *last = number;
                }
            }
            let obs = Observed {
                number,
                map: &map,
                last: &last,
                gap_from: number.saturating_sub(15).max(1),
                memory_from: number.saturating_sub(30).max(1),
                luminance: &luminance,
                least_change: 20 << 16,
            };
            eager.observe(obs, &bands);
            lazy.observe_with_repeat(obs, same_lum, None, Some(&arc), None, &bands);
            assert_eq!(lazy.still(), eager.still(), "frame {number}");
            assert_eq!(lazy.frames.len(), eager.frames.len(), "frame {number} kept");
            if let (Some(l), Some(e)) = (lazy.frames.back(), eager.frames.back()) {
                assert_eq!(l.tiles, e.tiles, "frame {number} entries");
            }
        }
    }

    #[test]
    fn div_share_reciprocal_matches_exact_division_for_all_valid_inputs() {
        use super::{SHARES, div_share};
        // Exhaustively check every window length 1..=256 across edge contrasts, multiples, and
        // dense positive/negative values, plus > 256 fallback lengths.
        for len in 1_usize..=256 {
            let len_i = i64::try_from(len).unwrap();
            let mut probes: Vec<i64> = vec![
                -65_535, -65_534, -32_768, -257, -256, -255, -1, 0, 1, 255, 256, 257, 32_768,
                65_534, 65_535,
            ];
            for k in 0..=256_i64 {
                let c = k * len_i;
                if c <= 65_535 {
                    probes.push(c);
                    probes.push(-c);
                    if c > 0 {
                        probes.push(c - 1);
                        probes.push(-(c - 1));
                    }
                    if c < 65_535 {
                        probes.push(c + 1);
                        probes.push(-(c + 1));
                    }
                }
            }
            for &c in &probes {
                assert_eq!(
                    div_share(c, len),
                    c * SHARES / len_i,
                    "div_share mismatch contrast={c} len={len}"
                );
            }
        }
        // Exhaustively check all contrasts in -65_535..=65_535 for common window lengths.
        for len in [1_usize, 2, 3, 5, 7, 13, 17, 31, 64, 127, 255, 256, 257, 512] {
            let len_i = i64::try_from(len).unwrap();
            for c in -65_535_i64..=65_535 {
                assert_eq!(
                    div_share(c, len),
                    c * SHARES / len_i,
                    "exhaustive div_share mismatch contrast={c} len={len}"
                );
            }
        }
    }

    #[test]
    fn edges_step_fast_path_matches_i128_reference() {
        use super::{LARGEST_STEP, SHARES};
        let ref_step = |moved: i64, contrast: i64| -> Option<i64> {
            (contrast > 0).then(|| {
                let step = i128::from(moved) * i128::from(SHARES * SAMPLE) / i128::from(contrast);
                i64::try_from(step.clamp(i128::from(-LARGEST_STEP), i128::from(LARGEST_STEP)))
                    .expect("clamped")
            })
        };
        let moved_vals = [
            i64::MIN / 2,
            -(1_i64 << 42),
            -10_000_000,
            -100,
            -1,
            0,
            1,
            100,
            10_000_000,
            1_i64 << 42,
            i64::MAX / 2,
        ];
        let contrast_vals = [
            -10,
            0,
            1,
            7,
            100,
            10_000_000,
            1_i64 << 42,
            1_i64 << 50,
            i64::MAX,
        ];
        for &m in &moved_vals {
            for &c in &contrast_vals {
                let e = Edges {
                    moved: m,
                    contrast: c,
                    pixels: 1,
                    jumped: 0,
                };
                assert_eq!(e.step(), ref_step(m, c), "moved={m} contrast={c}");
            }
        }
    }

    #[test]
    fn vertical_edge_col_mask_wide_frame_and_peer_grey_sharing_match_eager() {
        use std::sync::Arc;

        // Width > 128 tile-columns (138 tile-columns at tile=8) to test multi-word bitmask,
        // sparse vertical edges crossing a BAND_ROWS (row 15 <-> 16) boundary, chunk-masked
        // lazy grey codes as new chunks activate later, and peer grey-code sharing.
        const WIDTH: usize = 1104;
        const HEIGHT: usize = 48;
        let tiles = Tiles::new(8, WIDTH, HEIGHT);
        assert!(tiles.columns > 128);
        let bands = Bands::with_threads(WIDTH, core::num::NonZeroUsize::new(4).unwrap()).unwrap();
        let mut eager = Stillness::new(tiles, WIDTH, WIDTH * HEIGHT, grey());
        let mut peer_lazy = Stillness::new(tiles, WIDTH, WIDTH * HEIGHT, grey());
        let mut follower_lazy = Stillness::new(tiles, WIDTH, WIDTH * HEIGHT, grey());
        let mut last = vec![0_u32; WIDTH * HEIGHT];

        for number in 1..=25_u32 {
            let mut map = vec![MapPixel::default(); WIDTH * HEIGHT];
            // Sparse vertical stripes in tile-col 3 (x=24..32) and tile-col 132 (x=1056..1064),
            // crossing the band boundary row 15 <-> row 16.
            // Bring tile-col 132 in only on frame >= 8 to exercise lazy `before`/`reference` chunks.
            for row in 10..26 {
                let light = (row / 4) % 2 == 0;
                for x in 24..32 {
                    map[row * WIDTH + x] = MapPixel::on_stripe(light, 1, 2);
                }
                if number >= 8 {
                    for x in 1056..1064 {
                        map[row * WIDTH + x] = MapPixel::on_stripe(!light, 1, 2);
                    }
                }
            }
            // Horizontal stripes in tile-col 60 (x=480..512) with zero vertical edges.
            for row in 32..40 {
                for x in 480..512 {
                    let light = ((x - 480) / 4) % 2 == 0;
                    map[row * WIDTH + x] = MapPixel::on_stripe(light, 1, 2);
                }
            }
            let lum: Vec<u32> = (0..WIDTH * HEIGHT)
                .map(|p| {
                    let x = p % WIDTH;
                    let y = p / WIDTH;
                    let base = if (y / 4 + usize::try_from(number % 3).unwrap()).is_multiple_of(2) {
                        180_u32
                    } else {
                        50_u32
                    };
                    let code = (base
                        + u32::try_from((x + usize::try_from(number).unwrap()) % 17).unwrap())
                    .min(255);
                    code * code * 200
                })
                .collect();
            let lum_arc = Arc::new(lum.clone());
            for (l, m) in last.iter_mut().zip(&map) {
                if m.pairs != 0 {
                    *l = number;
                }
            }
            let obs = Observed {
                number,
                map: &map,
                last: &last,
                gap_from: number.saturating_sub(10).max(1),
                memory_from: number.saturating_sub(20).max(1),
                luminance: &lum,
                least_change: 20 << 16,
            };
            eager.observe(obs, &bands);
            peer_lazy.observe_with_repeat(obs, false, None, Some(&lum_arc), None, &bands);
            follower_lazy.observe_with_repeat(
                obs,
                false,
                None,
                Some(&lum_arc),
                Some(&peer_lazy),
                &bands,
            );
            // Verify vertical-edge column bitmask excludes the horizontal-only tile-column 60
            // and includes tile-col 3 (and tile-col 132 from frame 8 onward).
            let has_vert = |tc: usize| -> bool {
                ((peer_lazy.held_col_vertical_edges[tc >> 6] >> (tc & 63)) & 1) != 0
            };
            assert!(
                !has_vert(60),
                "horizontal-only tile-col must not set vertical-edge bit"
            );
            assert!(has_vert(3), "vertical-edge tile-col 3 must be set");
            if number >= 8 {
                assert!(
                    has_vert(132),
                    "vertical-edge tile-col 132 (>128) must be set"
                );
            }
            assert_eq!(peer_lazy.still(), eager.still(), "peer frame {number}");
            assert_eq!(
                follower_lazy.still(),
                eager.still(),
                "follower frame {number}"
            );
            assert_eq!(
                follower_lazy.frames.back().map(|k| &k.tiles),
                eager.frames.back().map(|k| &k.tiles),
                "follower entries frame {number}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 188 differential test verifying fused hold + ensure_held_codes across active, repeat-hold expiry, reference renewal, empty->active reset, and peer sharing"
    )]
    fn wave188_fused_hold_and_ensure_held_codes_matches_unfused_bit_exact() {
        use crate::bands::BAND_ROWS;
        use std::sync::Arc;

        const WIDTH: usize = 320;
        const HEIGHT: usize = 96; // 6 bands of 16 rows
        let tiles = Tiles::new(16, WIDTH, HEIGHT);
        let bands = Bands::with_threads(WIDTH, core::num::NonZeroUsize::new(4).unwrap()).unwrap();
        let mut eager = Stillness::new(tiles, WIDTH, WIDTH * HEIGHT, grey());
        let mut fused_solo = Stillness::new(tiles, WIDTH, WIDTH * HEIGHT, grey());
        let mut fused_peer_follower = Stillness::new(tiles, WIDTH, WIDTH * HEIGHT, grey());
        let mut last = vec![0_u32; WIDTH * HEIGHT];
        let mut prev_lum: Option<Arc<Vec<u32>>> = None;

        // 40-frame sequence exercising:
        // - 1..=3:   empty frames (zero-barrier fast path)
        // - 4..=10:  active bands 0..2 (empty->active + distinct frames)
        // - 11..=14: repeated luminance frames (`same_luminance = true`) with gap_from advancing
        //            past `hold_through` to expire held pixels inside fused repeat-hold path!
        // - 15..=22: expanding active region into bands 3..5 + reference renewal (`memory_from`)
        // - 23..=28: empty map until all held pixels expire back to `CodeState::Empty`
        // - 29..=40: re-activation across scattered bands + alternating distinct/repeat frames
        for number in 1..=40_u32 {
            let is_repeat = matches!(number, 11..=14 | 34 | 35);
            let mut map = vec![MapPixel::default(); WIDTH * HEIGHT];
            let mut map_bands = [0_u64; 2];

            let mut set_rect = |r0: usize, r1: usize, c0: usize, c1: usize, phase: usize| {
                for row in r0..r1 {
                    let b = row / BAND_ROWS;
                    map_bands[b >> 6] |= 1_u64 << (b & 63);
                    for col in c0..c1 {
                        let light = ((col + phase) / 4).is_multiple_of(2);
                        map[row * WIDTH + col] = MapPixel::on_stripe(light, 1, 2);
                    }
                }
            };
            match number {
                4..=10 => set_rect(0, 32, 16, 128, (number as usize) % 4),
                11..=14 => {
                    // Only keep top band in map on repeats so band 1 expires via `gap_from`!
                    set_rect(0, 16, 16, 128, 2);
                }
                15..=22 => {
                    set_rect(0, 32, 16, 128, (number as usize) % 4);
                    set_rect(48, 96, 160, 304, (number as usize) % 3);
                }
                29..=40 => {
                    set_rect(12, 44, 48, 208, (number as usize) % 4);
                    if number >= 33 {
                        set_rect(64, 96, 224, 320, (number as usize) % 2);
                    }
                }
                _ => {}
            }

            let lum_arc = if is_repeat && let Some(prev) = prev_lum.as_ref() {
                Arc::clone(prev)
            } else {
                let lum: Vec<u32> = (0..WIDTH * HEIGHT)
                    .map(|p| {
                        let x = p % WIDTH;
                        let y = p / WIDTH;
                        let base = if ((x + y) / 4 + (number as usize % 3)).is_multiple_of(2) {
                            190_u32
                        } else {
                            45_u32
                        };
                        let code =
                            (base + u32::try_from((x + number as usize) % 19).unwrap()).min(255);
                        code * code * 200
                    })
                    .collect();
                let arc = Arc::new(lum);
                prev_lum = Some(Arc::clone(&arc));
                arc
            };

            for (l, m) in last.iter_mut().zip(&map) {
                if m.pairs != 0 {
                    *l = number;
                }
            }
            let gap_from = number.saturating_sub(2).max(1);
            let memory_from = number.saturating_sub(8).max(1);
            let obs = Observed {
                number,
                map: &map,
                last: &last,
                gap_from,
                memory_from,
                luminance: &lum_arc,
                least_change: 20 << 16,
            };

            eager.observe_with_repeat(obs, is_repeat, Some(map_bands), None, None, &bands);
            fused_solo.observe_with_repeat(
                obs,
                is_repeat,
                Some(map_bands),
                Some(&lum_arc),
                None,
                &bands,
            );
            fused_peer_follower.observe_with_repeat(
                obs,
                is_repeat,
                Some(map_bands),
                Some(&lum_arc),
                Some(&fused_solo),
                &bands,
            );

            assert_eq!(
                fused_solo.still(),
                eager.still(),
                "frame {number} standalone fused still mismatch"
            );
            assert_eq!(
                fused_solo.held, eager.held,
                "frame {number} standalone fused held mismatch"
            );
            assert_eq!(
                fused_solo.band_any_held, eager.band_any_held,
                "frame {number} standalone band_any_held mismatch"
            );
            assert_eq!(
                fused_solo.band_held_chunks, eager.band_held_chunks,
                "frame {number} standalone band_held_chunks mismatch"
            );
            assert_eq!(
                fused_solo.held_col_vertical_edges, eager.held_col_vertical_edges,
                "frame {number} standalone held_col_vertical_edges mismatch"
            );
            assert_eq!(
                fused_solo.frames.back().map(|k| &k.tiles),
                eager.frames.back().map(|k| &k.tiles),
                "frame {number} standalone frames mismatch"
            );
            assert_eq!(
                fused_peer_follower.still(),
                eager.still(),
                "frame {number} peer-shared fused still mismatch"
            );
            assert_eq!(
                fused_peer_follower.frames.back().map(|k| &k.tiles),
                eager.frames.back().map(|k| &k.tiles),
                "frame {number} peer-shared frames mismatch"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test across 90-frame SkipAll/HoldOnly/Full regimes and stationary checkerboard tie-band verification"
    )]
    fn wave192_far_history_elision_and_empty_band_gather_match_full_bit_exact() {
        use super::StillMode;
        use std::sync::Arc;

        // 192x160 (10 bands of 16 rows) with sparse vertical & horizontal stripes so
        // `ColumnBuffers::gather` skips empty bands via `band_any_held`, while testing all 3
        // far-history elision regimes (SkipAll -> HoldOnly -> Full) across:
        // - continuous active stripes (vertical + horizontal),
        // - mid-SkipAll empty gap (`reset_empty`),
        // - pixel appearing at `hold_warmup - 1` expiring at `k0` on a repeat frame,
        // - `renew_reference` firing during SkipAll and HoldOnly,
        // - second SkipAll -> HoldOnly -> Full cycle,
        // - 2x `axis()` tie-band soundness guard at `k0`.
        let width = 192;
        let height = 160;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();
        let make_lum = |code_light: u32,
                        code_dark: u32,
                        horizontal: bool,
                        sparse_vert: bool|
         -> Arc<Vec<u32>> {
            let mut lum = vec![0_u32; pixels];
            for y in 0..height {
                for x in 0..width {
                    if sparse_vert && !(16..48).contains(&y) && !(112..144).contains(&y) {
                        continue;
                    }
                    let light = if horizontal {
                        (y / 2) % 2 == 0
                    } else {
                        (x / 2) % 2 == 0
                    };
                    let code = if light { code_light } else { code_dark };
                    lum[y * width + x] = code * code * 200;
                }
            }
            Arc::new(lum)
        };
        let make_map =
            |horizontal: bool, sparse_vert: bool, active: bool| -> (Vec<MapPixel>, [u64; 2]) {
                let mut map = vec![MapPixel::default(); pixels];
                let mut mb = [0_u64; 2];
                if !active {
                    return (map, mb);
                }
                for y in 0..height {
                    if sparse_vert && !(16..48).contains(&y) && !(112..144).contains(&y) {
                        continue;
                    }
                    let b = y / crate::bands::BAND_ROWS;
                    mb[b >> 6] |= 1_u64 << (b & 63);
                    for x in 0..width {
                        let light = if horizontal {
                            (y / 2) % 2 == 0
                        } else {
                            (x / 2) % 2 == 0
                        };
                        map[y * width + x] = MapPixel::on_stripe(light, 0, 1);
                    }
                }
                (map, mb)
            };

        // Sequence of 90 frames with queried `current` frames at 45 and 88:
        // gap_window = 5 (`gap_from = n.saturating_sub(4).max(1)`),
        // turn_memory = 10 (`memory_from = n.saturating_sub(9).max(1)`).
        // For next_cur = 45: memory_from(45) = 36, k0 = 35, hold_warmup = gap_from(35) - 1 = 30.
        // For next_cur = 88: memory_from(88) = 79, k0 = 78, hold_warmup = gap_from(78) - 1 = 73.
        let mut full_ref = Stillness::new(tiles, width, pixels, grey());
        let mut elided = Stillness::new(tiles, width, pixels, grey());
        let mut last = vec![0_u32; pixels];
        let mut prev_map = vec![MapPixel::default(); pixels];
        let mut last_non_empty = 0_u32;
        let mut prev_lum: Option<Arc<Vec<u32>>> = None;

        for number in 1..=90_u32 {
            let gap_from = number.saturating_sub(4).max(1);
            let memory_from = number.saturating_sub(9).max(1);
            let current = number == 45 || number == 88;
            let skip_mode = if current {
                StillMode::Full
            } else if number < 30 {
                StillMode::SkipAll
            } else if number < 35 {
                StillMode::HoldOnly
            } else if number <= 45 {
                StillMode::Full
            } else if number < 73 {
                StillMode::SkipAll
            } else if number < 78 {
                StillMode::HoldOnly
            } else if number <= 88 {
                StillMode::Full
            } else {
                StillMode::SkipAll
            };

            // Exercise:
            // 1..=12: vertical edges (horizontal stripes) in sparse bands (tests empty-band gather!)
            // 13..=19: empty gap > 5f (triggers reset_empty during SkipAll)
            // 20..=29: active horizontal stripes, pixel active at frame 29 (hold_warmup - 1!)
            // 30..=35: empty repeat frames -> pixel from 29 stays held during 30..=34 and expires AT 35 (k0)!
            // 36..=45: active vertical edges (sparse bands) with repeats at 40..=42
            // 46..=72: active horizontal stripes spanning > turn_memory (triggers renew_reference during SkipAll)
            // 73..=88: active stripes with repeats at 75..=76 and 80..=82
            // 89..=90: post-last-current SkipAll
            let (active, horizontal, sparse_vert, is_repeat, code_light) = match number {
                1..=12 => (true, true, true, false, 200 + (number % 3) * 4),
                13..=19 => (false, true, true, number > 13, 20),
                20..=29 => (true, false, false, false, 190 + (number % 4) * 5),
                30..=35 => (false, false, false, number > 30, 15),
                36..=45 => (true, true, true, (40..=42).contains(&number), 210),
                46..=72 => (
                    true,
                    false,
                    false,
                    (60..=62).contains(&number),
                    180 + (number % 5) * 3,
                ),
                73..=88 => (
                    true,
                    true,
                    true,
                    (75..=76).contains(&number) || (80..=82).contains(&number),
                    220,
                ),
                _ => (true, false, false, false, 195),
            };
            let lum_arc = if is_repeat {
                Arc::clone(prev_lum.as_ref().expect("prev lum"))
            } else {
                make_lum(code_light, 20, horizontal, sparse_vert)
            };
            prev_lum = Some(Arc::clone(&lum_arc));
            let (map, map_bands) = if is_repeat {
                (prev_map.clone(), {
                    let mut mb = [0_u64; 2];
                    for y in 0..height {
                        if prev_map[y * width..(y + 1) * width]
                            .iter()
                            .any(|m| m.pairs != 0)
                        {
                            let b = y / crate::bands::BAND_ROWS;
                            mb[b >> 6] |= 1_u64 << (b & 63);
                        }
                    }
                    mb
                })
            } else {
                make_map(horizontal, sparse_vert, active)
            };
            if number > 1 && !is_repeat {
                for i in 0..pixels {
                    if prev_map[i].pairs != 0 && map[i].pairs == 0 {
                        last[i] = number - 1;
                    }
                }
            }
            let map_empty = map_bands == [0; 2];
            if !map_empty {
                last_non_empty = number;
            }
            let any_held_exact =
                !map_empty || (last_non_empty != 0 && last_non_empty + 1 >= gap_from);
            prev_map = map.clone();

            let obs = Observed {
                number,
                map: &map,
                last: &last,
                gap_from,
                memory_from,
                luminance: &lum_arc,
                least_change: 20 << 16,
            };

            full_ref.history_only = !current;
            full_ref.skip_mode = StillMode::Full;
            full_ref.observe_with_hint(
                obs,
                is_repeat,
                Some(map_bands),
                Some(&lum_arc),
                None,
                Some(any_held_exact),
                &bands,
            );

            elided.history_only = !current;
            elided.skip_mode = skip_mode;
            elided.observe_with_hint(
                obs,
                is_repeat,
                Some(map_bands),
                Some(&lum_arc),
                None,
                Some(any_held_exact),
                &bands,
            );

            assert_eq!(
                elided.is_empty(),
                full_ref.is_empty(),
                "frame {number}: is_empty mismatch"
            );
            assert_eq!(
                elided.reference_at, full_ref.reference_at,
                "frame {number}: reference_at mismatch"
            );
            assert!(
                !elided.skip_ambiguous(),
                "frame {number}: clean single-axis stripes must not trigger tie-band ambiguity"
            );
            if current {
                assert_eq!(
                    elided.still(),
                    full_ref.still(),
                    "frame {number}: queried still() must match unskipped bit-for-bit"
                );
                assert_eq!(
                    elided.held, full_ref.held,
                    "frame {number}: held plane must match unskipped bit-for-bit"
                );
            }
        }

        // Stationary tie-band verification: a checkerboard (`rows == cols` -> inside 2x tie band)
        // at `k0` after skipping seeds `alt_traces` instead of eagerly flagging `skip_ambiguous`,
        // and because both axes are stationary (`within_alt == within`) at a queried frame,
        // `skip_ambiguous()` stays `false` and `still()` matches full unskipped `Stillness`!
        let mut tie_elided = Stillness::new(tiles, width, pixels, grey());
        let mut tie_full = Stillness::new(tiles, width, pixels, grey());
        let mut lum_check = vec![0_u32; pixels];
        let mut map_check = vec![MapPixel::default(); pixels];
        for y in 0..height {
            for x in 0..width {
                let light = ((x / 2) + (y / 2)) % 2 == 0;
                let code = if light { 220_u32 } else { 20_u32 };
                lum_check[y * width + x] = code * code * 200;
                map_check[y * width + x] = MapPixel::on_stripe(light, 0, 1);
            }
        }
        let lum_check = Arc::new(lum_check);
        let zeros_last = vec![0_u32; pixels];
        let all_bands = [!0_u64, !0_u64];
        for (number, mode, history_only) in [
            (1_u32, StillMode::SkipAll, true),
            (2, StillMode::HoldOnly, true),
            (3, StillMode::Full, true),
            (4, StillMode::Full, false),
        ] {
            let obs = Observed {
                number,
                map: &map_check,
                last: &zeros_last,
                gap_from: 1,
                memory_from: 1,
                luminance: &lum_check,
                least_change: 20 << 16,
            };
            tie_full.history_only = history_only;
            tie_full.skip_mode = StillMode::Full;
            tie_full.observe_with_hint(
                obs,
                number > 1,
                Some(all_bands),
                Some(&lum_check),
                None,
                Some(true),
                &bands,
            );
            tie_elided.history_only = history_only;
            tie_elided.skip_mode = mode;
            tie_elided.observe_with_hint(
                obs,
                number > 1,
                Some(all_bands),
                Some(&lum_check),
                None,
                Some(true),
                &bands,
            );
        }
        assert!(
            !tie_elided.alt_traces.is_empty(),
            "checkerboard at k0 must seed sparse alt_traces"
        );
        assert!(
            !tie_elided.skip_ambiguous(),
            "stationary checkerboard where both axes agree must not trigger retry"
        );
        assert_eq!(tie_elided.still(), tie_full.still());
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies isolated (0, 0), inactive-pruned, and both-axes-failing tie-band cases against full Stillness"
    )]
    fn far_history_elision_tie_band_invariant_cases_do_not_trigger_retry() {
        use super::StillMode;
        use std::sync::Arc;

        type CaseFrame = (Arc<Vec<u32>>, Vec<MapPixel>, [u64; 2], bool);

        let width = 160_usize;
        let height = 160_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();
        let zeros_last = vec![0_u32; pixels];
        let all_bands = [!0_u64, !0_u64];

        let run_case = |frames: &[CaseFrame]| {
            let mut full = Stillness::new(tiles, width, pixels, grey());
            let mut elided = Stillness::new(tiles, width, pixels, grey());
            for (idx, (lum, map, mb, current)) in frames.iter().enumerate() {
                let number = u32::try_from(idx + 1).unwrap();
                let obs = Observed {
                    number,
                    map,
                    last: &zeros_last,
                    gap_from: number,
                    memory_from: 3.min(number),
                    luminance: lum,
                    least_change: 20 << 16,
                };
                let any_held = *mb != [0; 2];
                full.history_only = !current;
                full.skip_mode = StillMode::Full;
                full.observe_with_hint(
                    obs,
                    false,
                    Some(*mb),
                    Some(lum),
                    None,
                    Some(any_held),
                    &bands,
                );
                elided.history_only = !current;
                elided.skip_mode = match number {
                    1 => StillMode::SkipAll,
                    2 => StillMode::HoldOnly,
                    _ => StillMode::Full,
                };
                elided.observe_with_hint(
                    obs,
                    false,
                    Some(*mb),
                    Some(lum),
                    None,
                    Some(any_held),
                    &bands,
                );
            }
            (full, elided)
        };

        // 1. Isolated `(0, 0)` active tile (single polarity, zero row & column contrast -> in tie band).
        let mut isolated_lum = vec![20_u32 * 20 * 200; pixels];
        let mut isolated_map = vec![MapPixel::default(); pixels];
        for y in 0..8 {
            for x in 0..8 {
                isolated_lum[y * width + x] = 220 * 220 * 200;
                isolated_map[y * width + x] = MapPixel::on_stripe(true, 0, 1);
            }
        }
        let iso_lum = Arc::new(isolated_lum);
        let iso_mb = [1_u64, 0];
        let (full, elided) = run_case(&[
            (Arc::clone(&iso_lum), isolated_map.clone(), iso_mb, false),
            (Arc::clone(&iso_lum), isolated_map.clone(), iso_mb, false),
            (Arc::clone(&iso_lum), isolated_map.clone(), iso_mb, false), // k0: (0, 0) tile
            (Arc::clone(&iso_lum), isolated_map.clone(), iso_mb, true),  // queried
        ]);
        assert!(!elided.alt_traces.is_empty());
        assert!(
            !elided.skip_ambiguous(),
            "isolated (0, 0) tile must not trigger tie-band retry"
        );
        assert_eq!(elided.still(), full.still());

        // 2. Tie-band checkerboard tile at k0 that goes inactive before the queried frame.
        let mut check_lum = vec![0_u32; pixels];
        let mut check_map = vec![MapPixel::default(); pixels];
        for y in 0..height {
            for x in 0..width {
                let light = ((x / 2) + (y / 2)) % 2 == 0;
                let code = if light { 220_u32 } else { 20_u32 };
                check_lum[y * width + x] = code * code * 200;
                check_map[y * width + x] = MapPixel::on_stripe(light, 0, 1);
            }
        }
        let check_lum = Arc::new(check_lum);
        // On frame 4, deactivate top-half checkerboard tiles and leave only bottom-half vertical stripes.
        let mut bot_lum = vec![20_u32 * 20 * 200; pixels];
        let mut bot_map = vec![MapPixel::default(); pixels];
        let mut bot_mb = [0_u64; 2];
        for y in 96..height {
            let b = y / crate::bands::BAND_ROWS;
            bot_mb[b >> 6] |= 1_u64 << (b & 63);
            for x in 0..width {
                let light = (x / 2) % 2 == 0;
                let code = if light { 220_u32 } else { 20_u32 };
                bot_lum[y * width + x] = code * code * 200;
                bot_map[y * width + x] = MapPixel::on_stripe(light, 0, 1);
            }
        }
        let bot_lum = Arc::new(bot_lum);
        // Frame 3 = k0 (checkerboard in top half only so those tiles go inactive on frame 4).
        let mut top_check_map = vec![MapPixel::default(); pixels];
        let mut top_mb = [0_u64; 2];
        for y in 0..48 {
            let b = y / crate::bands::BAND_ROWS;
            top_mb[b >> 6] |= 1_u64 << (b & 63);
            for x in 0..width {
                let light = ((x / 2) + (y / 2)) % 2 == 0;
                top_check_map[y * width + x] = MapPixel::on_stripe(light, 0, 1);
            }
        }
        let (full, elided) = run_case(&[
            (Arc::clone(&check_lum), top_check_map.clone(), top_mb, false),
            (Arc::clone(&check_lum), top_check_map.clone(), top_mb, false),
            (Arc::clone(&check_lum), top_check_map.clone(), top_mb, false), // k0
            (Arc::clone(&bot_lum), bot_map.clone(), bot_mb, true), // top tiles inactive -> pruned!
        ]);
        assert!(
            elided.alt_traces.is_empty(),
            "inactive tie-band tiles must be pruned from alt_traces"
        );
        assert!(!elided.skip_ambiguous());
        assert_eq!(elided.still(), full.still());

        // 3. Moving/inverted checkerboard where BOTH axes jump/fail `still` at `next_cur`.
        let mut shifted_lum = vec![0_u32; pixels];
        for y in 0..height {
            for x in 0..width {
                let light = ((x / 2) + (y / 2)) % 2 == 0;
                // Invert every pixel so every edge along BOTH axes jumps by 200 codes!
                let code = if light { 20_u32 } else { 220_u32 };
                shifted_lum[y * width + x] = code * code * 200;
            }
        }
        let shifted_lum = Arc::new(shifted_lum);
        let (full, elided) = run_case(&[
            (Arc::clone(&check_lum), check_map.clone(), all_bands, false),
            (Arc::clone(&check_lum), check_map.clone(), all_bands, false),
            (Arc::clone(&check_lum), check_map.clone(), all_bands, false), // k0
            (Arc::clone(&shifted_lum), check_map.clone(), all_bands, true), // both axes fail
        ]);
        assert!(
            !elided.skip_ambiguous(),
            "moving checkerboard where both axes fail must not trigger retry"
        );
        assert_eq!(elided.still(), full.still());
        assert!(elided.still().iter().all(|s| !s.in_place && !s.unchanged));
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "constructs opposite axis-0 and axis-1 full references and verifies elided Stillness flags genuine tie-band ambiguity"
    )]
    fn far_history_elision_genuine_tie_band_ambiguity_triggers_retry() {
        use super::StillMode;
        use std::sync::Arc;

        // 160x160 with 16x16 tiles (10x10 = 100 tiles): center tile (5, 5) has a full 9x9 = 81
        // tile neighborhood (`>= LEAST_TILES = 64`).
        // Construct a pattern at `k0` where:
        // - ALL 100 tiles have row edges (`axis = 0`, `around.tiles[0] = [81, 81] >= 64`) with
        //   moderate contrast (`code 180` vs `code 120`, diff 60).
        // - ONLY tile columns 5..=9 (45 tiles in the 9x9 neighborhood `< LEAST_TILES = 64`!) also
        //   have column edges (`axis = 1`, checkerboard) with high contrast (`code 230` vs `code 20`,
        //   diff 210), so `rows <= 2 * cols && cols <= 2 * rows` holds at center tiles!
        // Under `axis = 0`: `around.tiles[0] >= 64` -> `AROUND_PLACE_SERIES` is Value -> `in_place = true`.
        // Under `axis = 1`: `around.tiles[1] < 64` -> `AROUND_PLACE_SERIES` is Unmeasured -> `in_place = false`.
        let width = 160_usize;
        let height = 160_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();
        let zeros_last = vec![0_u32; pixels];
        let all_bands = [!0_u64, !0_u64];

        let make_stripes = |horizontal: bool| -> (Arc<Vec<u32>>, Vec<MapPixel>) {
            let mut lum = vec![0_u32; pixels];
            let mut map = vec![MapPixel::default(); pixels];
            for y in 0..height {
                for x in 0..width {
                    let light = if horizontal {
                        (y / 2) % 2 == 0
                    } else {
                        (x / 2) % 2 == 0
                    };
                    let code = if light { 220_u32 } else { 20_u32 };
                    lum[y * width + x] = code * code * 200;
                    map[y * width + x] = MapPixel::on_stripe(light, 0, 1);
                }
            }
            (Arc::new(lum), map)
        };
        let (vert_lum, vert_map) = make_stripes(false); // strong axis = 0
        let (horiz_lum, horiz_map) = make_stripes(true); // strong axis = 1

        let mut amb_lum = vec![0_u32; pixels];
        let mut amb_map = vec![MapPixel::default(); pixels];
        for y in 0..height {
            for x in 0..width {
                let in_right_half = x >= 80;
                let light = if in_right_half {
                    ((x / 2) + (y / 2)) % 2 == 0
                } else {
                    (x / 2) % 2 == 0
                };
                let code = if in_right_half {
                    if light { 230_u32 } else { 20_u32 }
                } else if light {
                    180_u32
                } else {
                    120_u32
                };
                amb_lum[y * width + x] = code * code * 200;
                amb_map[y * width + x] = MapPixel::on_stripe(light, 0, 1);
            }
        }
        let amb_lum = Arc::new(amb_lum);

        let mut full_from_axis0 = Stillness::new(tiles, width, pixels, grey());
        let mut full_from_axis1 = Stillness::new(tiles, width, pixels, grey());
        let mut elided = Stillness::new(tiles, width, pixels, grey());

        // Frames 1..=2: establish opposite prior axes in the two unskipped references,
        // while `elided` skips them via `SkipAll` then `HoldOnly`.
        for (number, mode) in [(1_u32, StillMode::SkipAll), (2, StillMode::HoldOnly)] {
            let obs0 = Observed {
                number,
                map: &vert_map,
                last: &zeros_last,
                gap_from: 1,
                memory_from: 1,
                luminance: &vert_lum,
                least_change: 20 << 16,
            };
            let obs1 = Observed {
                number,
                map: &horiz_map,
                last: &zeros_last,
                gap_from: 1,
                memory_from: 1,
                luminance: &horiz_lum,
                least_change: 20 << 16,
            };
            full_from_axis0.history_only = true;
            full_from_axis0.observe_with_hint(
                obs0,
                false,
                Some(all_bands),
                Some(&vert_lum),
                None,
                Some(true),
                &bands,
            );
            full_from_axis1.history_only = true;
            full_from_axis1.observe_with_hint(
                obs1,
                false,
                Some(all_bands),
                Some(&horiz_lum),
                None,
                Some(true),
                &bands,
            );
            elided.history_only = true;
            elided.skip_mode = mode;
            elided.observe_with_hint(
                obs1,
                false,
                Some(all_bands),
                Some(&horiz_lum),
                None,
                Some(true),
                &bands,
            );
        }

        // Frame 3 (`k0`, `history_only = true`) and Frame 4 (queried `next_cur`, `history_only = false`):
        // Both frames show the ambiguous hybrid pattern (`memory_from = 4`, so `k0 = 3` is oldest kept).
        for (number, history_only) in [(3_u32, true), (4, false)] {
            let obs = Observed {
                number,
                map: &amb_map,
                last: &zeros_last,
                gap_from: 3,
                memory_from: 4,
                luminance: &amb_lum,
                least_change: 20 << 16,
            };
            for st in [&mut full_from_axis0, &mut full_from_axis1, &mut elided] {
                st.history_only = history_only;
                st.skip_mode = StillMode::Full;
                st.observe_with_hint(
                    obs,
                    number == 4,
                    Some(all_bands),
                    Some(&amb_lum),
                    None,
                    Some(true),
                    &bands,
                );
            }
            if history_only {
                assert!(
                    !elided.skip_ambiguous(),
                    "k0 (history_only) must defer ambiguity verification to queried show()"
                );
                assert!(!elided.alt_traces.is_empty());
            }
        }

        // Prove the two unskipped histories genuinely produce different `still()` outputs:
        assert_ne!(
            full_from_axis0.still(),
            full_from_axis1.still(),
            "prior axis 0 vs axis 1 must genuinely change still() on the hybrid tie-band pattern"
        );
        // And prove our sparse `alt_traces` check catches the ambiguity at the queried frame!
        assert!(
            elided.skip_ambiguous(),
            "genuine tie-band ambiguity affecting still() must set skip_ambiguous = true"
        );
    }

    fn allocated_stillness(tiles: Tiles) -> Stillness {
        let mut st = Stillness::new(tiles, 80, 80 * 80, grey());
        st.ensure_allocated();
        st
    }

    #[test]
    fn far_history_elision_joint_neighbor_ambiguity_caught() {
        use super::{
            AROUND_DIFFERENCE, AROUND_PLACE_SERIES, AltTileTrace, Entry, Kept, OWN_DIFFERENCE,
            SERIES, series_floors,
        };
        use std::collections::VecDeque;

        // 5x5 tile grid (25 tiles). Helper builds an active Entry with custom `known` flags.
        let tiles = Tiles::new(16, 80, 80);
        let make_entry = |axis: u8, known: [Known; SERIES]| Entry {
            axis,
            known,
            at: [0; SERIES],
        };
        let all_ok = [Known::Value; SERIES];
        let no_around_place = [
            Known::Value,
            Known::Value,
            Known::Value,
            Known::Unmeasured,
            Known::Value,
        ];
        let own_edge_jumped = [
            Known::Jumped,
            Known::Value,
            Known::Value,
            Known::Unmeasured,
            Known::Value,
        ];
        let floors = series_floors(20 << 16);

        // Case 1: Tile `u = (2, 2)` (index 12) is NOT in `alt_traces`, and its neighbor
        // `v = (2, 3)` (index 13) IS in `alt_traces`. `v` has `AROUND_PLACE_SERIES = Unmeasured`
        // under both axes (so `still[v]` is ALWAYS `false`), while `v`'s `own` edge is `Value`
        // under primary (`still[u].in_place = true`) and `Jumped` under alt (`still[u].in_place = false`).
        // Only a neighbor-aware check catches that `still[u]` flips!
        let mut st = allocated_stillness(tiles);
        let mut kept_tiles = vec![Entry::default(); tiles.count()];
        kept_tiles[12] = make_entry(0, all_ok);
        kept_tiles[13] = make_entry(0, no_around_place);
        st.frames.push_back(Kept {
            number: 10,
            tiles: kept_tiles,
        });
        st.within[12] = [true; SERIES];
        st.within[13] = [true, true, true, false, true];
        st.alt_traces.push(AltTileTrace {
            tile: 13,
            entries: VecDeque::from([(10, make_entry(1, own_edge_jumped))]),
        });
        st.check_alt_traces(floors);
        assert!(
            st.skip_ambiguous(),
            "neighbor-only ambiguity where v's own still is constant must still flag u's flip"
        );

        // Case 2: Two adjacent ambiguous tiles `v1 = (2, 2)` (12) and `v2 = (2, 3)` (13), where
        // each tile's primary `within` has all true, and each tile's alt fails `OWN_DIFFERENCE`
        // (leaving `in_place` true but flipping `unchanged` on both tiles jointly).
        let mut st2 = allocated_stillness(tiles);
        let mut kept_tiles2 = vec![Entry::default(); tiles.count()];
        kept_tiles2[12] = make_entry(0, all_ok);
        kept_tiles2[13] = make_entry(0, all_ok);
        st2.frames.push_back(Kept {
            number: 10,
            tiles: kept_tiles2,
        });
        st2.within[12] = [true; SERIES];
        st2.within[13] = [true; SERIES];
        let mut alt_diff_fail = all_ok;
        alt_diff_fail[OWN_DIFFERENCE] = Known::Unmeasured;
        for tile in [12_usize, 13] {
            st2.alt_traces.push(AltTileTrace {
                tile,
                entries: VecDeque::from([(10, make_entry(1, alt_diff_fail))]),
            });
        }
        st2.check_alt_traces(floors);
        assert!(
            st2.skip_ambiguous(),
            "joint adjacent ambiguous tiles flipping unchanged must set skip_ambiguous = true"
        );

        // Case 3: Two adjacent ambiguous tiles `v1 = 12` and `v2 = 13` where `within_alt != within`
        // on `AROUND_DIFFERENCE` / `OWN_DIFFERENCE`, BUT an unambiguous shared neighbor `w = (2, 1)`
        // (index 11) and `w2 = (2, 4)` (index 14) already force `in_place = false` for ALL affected
        // tiles (`11, 12, 13, 14`) -> `still_min == still_max == Still::default()` -> MUST NOT flag!
        let mut st3 = allocated_stillness(tiles);
        let mut kept_tiles3 = vec![Entry::default(); tiles.count()];
        let mut fixed_fail = all_ok;
        fixed_fail[0] = Known::Jumped;
        fixed_fail[AROUND_PLACE_SERIES] = Known::Unmeasured;
        kept_tiles3[11] = make_entry(0, fixed_fail);
        kept_tiles3[12] = make_entry(0, all_ok);
        kept_tiles3[13] = make_entry(0, all_ok);
        kept_tiles3[14] = make_entry(0, fixed_fail);
        st3.frames.push_back(Kept {
            number: 10,
            tiles: kept_tiles3,
        });
        st3.within[11] = [false, true, true, false, true];
        st3.within[12] = [true; SERIES];
        st3.within[13] = [true; SERIES];
        st3.within[14] = [false, true, true, false, true];
        let mut alt_around_diff_fail = all_ok;
        alt_around_diff_fail[AROUND_DIFFERENCE] = Known::Unmeasured;
        for tile in [12_usize, 13] {
            st3.alt_traces.push(AltTileTrace {
                tile,
                entries: VecDeque::from([(10, make_entry(1, alt_around_diff_fail))]),
            });
        }
        st3.check_alt_traces(floors);
        assert!(
            !st3.skip_ambiguous(),
            "when unambiguous neighbors already force still = false for all affected tiles, skip_ambiguous must stay false"
        );
    }

    #[test]
    fn wave197_hold_only_skip_col_vert_and_zero_touch_hold_match_full_on_vertical_edges() {
        use super::StillMode;
        use core::num::NonZeroUsize;
        use std::sync::Arc;

        let width = 64_usize;
        let height = 48_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, NonZeroUsize::new(2).unwrap()).unwrap();
        let mut full = Stillness::new(tiles, width, pixels, grey());
        let mut fast = Stillness::new(tiles, width, pixels, grey());

        // Horizontal stripes create vertical edges (opposing polarity between adjacent rows),
        // exercising `col_vert` elision during `HoldOnly` followed by full recovery at `k0`.
        let mut last = vec![0_u32; pixels];
        let mut prev_map = vec![MapPixel::default(); pixels];
        for n in 1..=30_u32 {
            let mut map = vec![MapPixel::default(); pixels];
            let mut lum = vec![0_u32; pixels];
            let active = n != 10;
            for y in 0..height {
                let light = (y / 2).is_multiple_of(2);
                let code = if light { 200_u32 } else { 40_u32 };
                let lv = code * code * 200;
                for x in 0..width {
                    let i = y * width + x;
                    lum[i] = lv;
                    if active && (16..48).contains(&x) && (8..40).contains(&y) {
                        map[i] = MapPixel::on_stripe(light, 0, 1);
                    }
                    if prev_map[i].pairs != 0 && map[i].pairs == 0 {
                        last[i] = n - 1;
                    }
                }
            }
            let lum_arc = Arc::new(lum);
            let gap_from = n.saturating_sub(4).max(1);
            let memory_from = n.saturating_sub(8).max(1);
            let obs = Observed {
                number: n,
                map: &map,
                last: &last,
                gap_from,
                memory_from,
                luminance: &lum_arc,
                least_change: 20 * 65_536,
            };
            full.history_only = false;
            full.skip_mode = StillMode::Full;
            full.observe_with_hint(obs, false, None, Some(&lum_arc), None, Some(true), &bands);

            let cur = n >= 26;
            fast.history_only = !cur;
            fast.skip_mode = if n < 12 {
                StillMode::SkipAll
            } else if n < 17 {
                StillMode::HoldOnly
            } else {
                StillMode::Full
            };
            fast.observe_with_hint(obs, false, None, Some(&lum_arc), None, Some(true), &bands);

            if cur {
                assert!(
                    !fast.skip_ambiguous(),
                    "frame {n}: unambiguous horizontal stripes must not flag ambiguity"
                );
                assert_eq!(
                    fast.still(),
                    full.still(),
                    "frame {n}: vertical-edge HoldOnly -> Full stillness mismatch"
                );
            }
            prev_map = map;
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "multi-frame test comparing eager, lazy, u8, u16 and fused stillness paths"
    )]
    fn shared_grey_code_plane_u8_vs_u16_vs_fallback_bit_exact() {
        use crate::bands::BAND_ROWS;
        use core::num::NonZeroUsize;
        use std::sync::Arc;

        let width = 64_usize;
        let height = 48_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();
        let grey = GreyCodes::new((0_u32..256).map(|c| c * c * 200).collect());
        assert!(grey.is_u8(), "256-level SDR table must fit u8");

        let pool = Arc::new(super::GreyCodePool::default());
        let mut s_eager = Stillness::new(tiles, width, pixels, grey.clone());
        let mut s_lazy = Stillness::new(tiles, width, pixels, grey.clone());
        let mut s_u8 = Stillness::new(tiles, width, pixels, grey.clone());
        let mut s_u16 = Stillness::new(tiles, width, pixels, grey.clone());
        let mut s_fused_u8 = Stillness::new(tiles, width, pixels, grey.clone());

        let mut last = vec![0_u32; pixels];
        let mut prev_map = vec![MapPixel::default(); pixels];
        let mut fused_first = vec![0_u32; pixels];
        let mut fused_last = vec![0_u32; pixels];
        let mut prev_lum = Vec::new();
        let mut prev_u8_arc: Option<Arc<super::GreyCodePlane>> = None;
        let mut prev_u16_arc: Option<Arc<super::GreyCodePlane>> = None;
        let mut recycled_ptr: Option<usize> = None;

        for n in 1..=26_u32 {
            // Exercise empty reset, repeat frames, moving stripes, stationary stripes, and ref renewal.
            let is_empty = n == 11 || n == 12;
            let same_lum = n == 4 || n == 5 || n == 16;
            let lum = if same_lum && !prev_lum.is_empty() {
                prev_lum.clone()
            } else {
                let mut v = vec![0_u32; pixels];
                for y in 0..height {
                    for x in 0..width {
                        let phase = if n < 10 {
                            (x + usize::try_from(n).expect("n")) % 8
                        } else {
                            (y + usize::try_from(n / 2).expect("n")) % 8
                        };
                        let code = if phase < 4 {
                            40 + (n * 3) % 40
                        } else {
                            180 + (n * 5) % 50
                        };
                        v[y * width + x] = code * code * 200;
                    }
                }
                v
            };

            let mut map = vec![MapPixel::default(); pixels];
            if !is_empty {
                for y in 0..height {
                    for x in 0..width {
                        // Leave some tiles empty to exercise tile_any_held pruning too.
                        if (x / 16 == 1 && y / 16 == 1) || (x / 16 == 3 && y / 16 == 0) {
                            continue;
                        }
                        let phase = if n < 10 {
                            (x + usize::try_from(n).expect("n")) % 8
                        } else {
                            (y + usize::try_from(n / 2).expect("n")) % 8
                        };
                        map[y * width + x] = MapPixel::on_stripe(phase >= 4, 0, 6);
                    }
                }
            }
            if n > 1 {
                for (l, px) in last.iter_mut().zip(&prev_map) {
                    if px.pairs != 0 {
                        *l = n - 1;
                    }
                }
            }

            let lo = lum.iter().copied().min().unwrap_or(0);
            let hi = lum.iter().copied().max().unwrap_or(0);
            let u8_arc = if same_lum {
                Arc::clone(prev_u8_arc.as_ref().expect("prev u8"))
            } else {
                let mut buf = pool.take_buf(true, pixels);
                if let super::GreyCodeBuf::U8(ref v) = buf
                    && let Some(ptr) = recycled_ptr
                {
                    assert_eq!(
                        v.as_ptr() as usize,
                        ptr,
                        "GreyCodePool should reuse dropped u8 buffer"
                    );
                    recycled_ptr = None;
                }
                grey.convert_band(&lum, lo, hi, &mut buf, 0..pixels);
                pool.freeze(buf)
            };
            let u16_arc = if same_lum {
                Arc::clone(prev_u16_arc.as_ref().expect("prev u16"))
            } else {
                let mut buf = pool.take_buf(false, pixels);
                grey.convert_band(&lum, lo, hi, &mut buf, 0..pixels);
                pool.freeze(buf)
            };
            assert_eq!(u8_arc.as_u8().expect("u8").len(), pixels, "u8 plane length");
            assert_eq!(
                u16_arc.as_u16().expect("u16").len(),
                pixels,
                "u16 plane length"
            );

            let lum_arc = Arc::new(lum.clone());
            let gap_from = n.saturating_sub(2).max(1);
            let memory_from = n.saturating_sub(5).max(1);
            let obs = Observed {
                number: n,
                map: &map,
                last: &last,
                gap_from,
                memory_from,
                luminance: &lum,
                least_change: 20 * 65_536,
            };

            s_eager.observe_with_hint_and_roles(
                obs, same_lum, None, None, None, None, None, None, &bands,
            );
            s_lazy.observe_with_hint_and_roles(
                obs,
                same_lum,
                None,
                None,
                Some(&lum_arc),
                None,
                None,
                None,
                &bands,
            );
            s_u8.observe_with_hint_and_roles(
                obs,
                same_lum,
                None,
                None,
                Some(&lum_arc),
                Some(&u8_arc),
                None,
                None,
                &bands,
            );
            s_u16.observe_with_hint_and_roles(
                obs,
                same_lum,
                None,
                None,
                Some(&lum_arc),
                Some(&u16_arc),
                None,
                None,
                &bands,
            );

            if n > 1 && !same_lum {
                let mut bm = [0_u64; 2];
                let mut bb = [0_u64; 2];
                for b in 0..height.div_ceil(BAND_ROWS) {
                    let s = b * BAND_ROWS * width;
                    let e = ((b + 1) * BAND_ROWS * width).min(pixels);
                    if map[s..e].iter().any(|p| p.pairs != 0) {
                        bm[b >> 6] |= 1_u64 << (b & 63);
                    }
                    if prev_map[s..e].iter().any(|p| p.pairs != 0) {
                        bb[b >> 6] |= 1_u64 << (b & 63);
                    }
                }
                let outcome = s_fused_u8.fused_presence_and_hold(
                    n,
                    gap_from,
                    memory_from,
                    &map,
                    &prev_map,
                    &mut fused_first,
                    &mut fused_last,
                    bm,
                    bb,
                    None,
                    None,
                    Some(&lum_arc),
                    Some(&u8_arc),
                    None,
                    &bands,
                );
                let obs_fused = Observed {
                    last: &fused_last,
                    ..obs
                };
                s_fused_u8.finish_after_fused_hold(
                    obs_fused,
                    Some(&lum_arc),
                    None,
                    outcome,
                    &bands,
                );
            } else {
                for (idx, px) in map.iter().enumerate() {
                    if px.pairs != 0 && (fused_first[idx] == 0 || fused_last[idx] + 1 < gap_from) {
                        fused_first[idx] = n;
                    }
                }
                let obs_fused = Observed {
                    last: &fused_last,
                    ..obs
                };
                s_fused_u8.observe_with_hint_and_roles(
                    obs_fused,
                    same_lum,
                    None,
                    None,
                    Some(&lum_arc),
                    Some(&u8_arc),
                    None,
                    None,
                    &bands,
                );
            }

            assert_eq!(
                s_u8.still(),
                s_eager.still(),
                "frame {n}: u8 vs eager still"
            );
            assert_eq!(
                s_u16.still(),
                s_eager.still(),
                "frame {n}: u16 vs eager still"
            );
            assert_eq!(
                s_lazy.still(),
                s_eager.still(),
                "frame {n}: lazy vs eager still"
            );
            assert_eq!(
                s_fused_u8.still(),
                s_eager.still(),
                "frame {n}: fused_u8 vs eager still"
            );
            assert!(
                s_u8.now.is_empty() && s_u8.before.is_empty() && s_u8.reference.is_empty(),
                "frame {n}: shared u8 path must not allocate fallback u16 planes"
            );

            // Capture pointer on empty reset so the next non-empty frame verifies pool reuse.
            if n == 12 {
                if let Some(prev) = prev_u8_arc.take() {
                    let p = prev.as_u8().expect("u8").as_ptr() as usize;
                    drop(prev);
                    if Arc::strong_count(&u8_arc) == 1 {
                        recycled_ptr = Some(u8_arc.as_u8().expect("u8").as_ptr() as usize);
                        let _ = p;
                    }
                }
                prev_u8_arc = None;
            } else {
                prev_u8_arc = Some(u8_arc);
            }
            prev_u16_arc = Some(u16_arc);
            prev_lum = lum;
            prev_map = map;
        }
        pool.trim(0);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "grid sweep comparing pruned u8/u16 row and column sums against full reference"
    )]
    fn tile_any_held_pruned_sum_rows_and_column_gather_match_full_scan() {
        use super::AXES;
        use crate::bands::BAND_ROWS;
        use core::num::NonZeroUsize;

        let grey = GreyCodes::new((0_u32..256).map(|c| c * c * 200).collect());

        for (width, height, side) in [
            (48_usize, 32_usize, 16_usize),
            (53, 37, 16),
            (40, 28, 8),
            (64, 48, 32),
        ] {
            let pixels = width * height;
            let tiles = Tiles::new(u32::try_from(side).expect("side"), width, height);
            let bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();
            let col_tile: Vec<usize> = (0..width).map(|c| c / side).collect();
            let row_tile: Vec<usize> = (0..height).map(|r| r / side).collect();

            // Deterministic pseudo-random sparse held pattern with runs crossing active tile
            // boundaries, empty tiles between active tiles, and repeated rows/columns.
            let mut state = 0x517c_c1b7_2722_0a95_u64
                ^ ((width as u64) << 16)
                ^ ((height as u64) << 8)
                ^ (side as u64);
            let mut next = || -> u64 {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                state >> 32
            };

            let mut active_tile = vec![false; tiles.count()];
            for (t, slot) in active_tile.iter_mut().enumerate() {
                // Make ~50% of tiles active, including adjacent active pairs and isolated tiles.
                *slot = (t % 3 != 1) && (next() & 3 != 0);
            }
            // Guarantee at least one adjacent pair of active tiles horizontally and vertically.
            if tiles.columns >= 3 && tiles.rows >= 2 {
                active_tile[0] = true;
                active_tile[1] = true;
                active_tile[2] = false;
                active_tile[tiles.columns] = true;
            }

            let mut held = vec![0_u8; pixels];
            let mut now_u8 = vec![0_u8; pixels];
            let mut before_u8 = vec![0_u8; pixels];
            let mut ref_u8 = vec![0_u8; pixels];
            for y in 0..height {
                let ty = y / side;
                let copy_prev_row = y > 0 && (y % side) == 2 && (y - 1) / side == ty;
                if copy_prev_row {
                    let prev = (y - 1) * width;
                    let cur = y * width;
                    held.copy_within(prev..prev + width, cur);
                    now_u8.copy_within(prev..prev + width, cur);
                    before_u8.copy_within(prev..prev + width, cur);
                    ref_u8.copy_within(prev..prev + width, cur);
                    continue;
                }
                for x in 0..width {
                    let tc = x / side;
                    let t = ty * tiles.columns + tc;
                    let idx = y * width + x;
                    now_u8[idx] = u8::try_from(next() & 0xff).expect("u8");
                    before_u8[idx] = u8::try_from(next() & 0xff).expect("u8");
                    ref_u8[idx] = u8::try_from(next() & 0xff).expect("u8");
                    if active_tile[t] {
                        let r = next() % 10;
                        held[idx] = if r < 4 {
                            HELD
                        } else if r < 8 {
                            HELD | LIGHT
                        } else {
                            0
                        };
                    }
                }
            }
            // Make one column duplicate another within tile-column 0 to test col_read `same_as_prev`.
            if width >= 4 {
                for y in 0..height {
                    held[y * width + 2] = held[y * width + 1];
                    now_u8[y * width + 2] = now_u8[y * width + 1];
                    before_u8[y * width + 2] = before_u8[y * width + 1];
                    ref_u8[y * width + 2] = ref_u8[y * width + 1];
                }
            }

            // Compute exact tile_any_held, band_any_held, col_vert bitsets from `held`.
            let mut tile_any_held = vec![0_u64; tiles.count().div_ceil(64)];
            let mut band_any_held = [0_u64; 2];
            let mut col_vert = vec![0_u64; tiles.columns.div_ceil(64)];
            for y in 0..height {
                let b = y / BAND_ROWS;
                for x in 0..width {
                    let h = held[y * width + x];
                    if h != 0 {
                        let t = (y / side) * tiles.columns + (x / side);
                        tile_any_held[t >> 6] |= 1_u64 << (t & 63);
                        if b < 128 {
                            band_any_held[b >> 6] |= 1_u64 << (b & 63);
                        }
                        if y > 0 {
                            let above = held[(y - 1) * width + x];
                            if above != 0 && above != h {
                                let tc = x / side;
                                col_vert[tc >> 6] |= 1_u64 << (tc & 63);
                            }
                        }
                    }
                }
            }

            let now_u16: Vec<u16> = now_u8.iter().map(|&v| u16::from(v)).collect();
            let before_u16: Vec<u16> = before_u8.iter().map(|&v| u16::from(v)).collect();
            let ref_u16: Vec<u16> = ref_u8.iter().map(|&v| u16::from(v)).collect();

            for before_equals_now in [false, true] {
                let read_u8 = Read {
                    held: &held,
                    now: &now_u8,
                    before: if before_equals_now {
                        &now_u8
                    } else {
                        &before_u8
                    },
                    reference: &ref_u8,
                };
                let read_u16 = Read {
                    held: &held,
                    now: &now_u16,
                    before: if before_equals_now {
                        &now_u16
                    } else {
                        &before_u16
                    },
                    reference: &ref_u16,
                };

                // Unpruned full-frame reference sums.
                let mut ref_sums = vec![Sums::default(); tiles.count()];
                for (y, &rt) in row_tile.iter().enumerate() {
                    let row_start = y * width;
                    for (x, &ct) in col_tile.iter().enumerate() {
                        let h = held[row_start + x];
                        if h == 0 {
                            continue;
                        }
                        let t = rt * tiles.columns + ct;
                        let light = usize::from(h & LIGHT != 0);
                        let st = &mut ref_sums[t].stripes[light];
                        if !before_equals_now {
                            st.changed += grey.level(now_u16[row_start + x])
                                - grey.level(before_u16[row_start + x]);
                        }
                        st.pixels += 1;
                    }
                    let line = Line {
                        first: row_start,
                        stride: 1,
                        length: width,
                    };
                    read_u16.edges_along_indexed(line, |x, rising, moved, share, jumped| {
                        let t = rt * tiles.columns + col_tile[x];
                        ref_sums[t].edges[0][usize::from(rising)]
                            .add(&Edges::of_pixel(moved, share, jumped));
                    });
                }
                for (x, &ct) in col_tile.iter().enumerate() {
                    let line = Line {
                        first: x,
                        stride: width,
                        length: height,
                    };
                    read_u16.edges_along_indexed(line, |y, rising, moved, share, jumped| {
                        let t = row_tile[y] * tiles.columns + ct;
                        ref_sums[t].edges[1][usize::from(rising)]
                            .add(&Edges::of_pixel(moved, share, jumped));
                    });
                }

                // Pruned u8 path, in both forms.
                for may_use_avx2 in [false, true] {
                    let mut row_parts = vec![(0, Vec::new()); height.div_ceil(BAND_ROWS)];
                    let mut col_parts = vec![Vec::new(); tiles.columns];
                    let (act_rows, act_cols) = super::sum_planes_into(
                        read_u8,
                        tiles,
                        width,
                        height,
                        &grey,
                        &col_tile,
                        &row_tile,
                        before_equals_now,
                        band_any_held,
                        &tile_any_held,
                        true,
                        &col_vert,
                        &mut row_parts,
                        &mut col_parts,
                        &bands,
                        may_use_avx2,
                    );
                    let mut got_sums = vec![Sums::default(); tiles.count()];
                    for ((first, part), active) in row_parts.iter().zip(act_rows) {
                        if !active {
                            continue;
                        }
                        for (off, s) in part.iter().enumerate() {
                            got_sums[*first + off].add(s);
                        }
                    }
                    for tc in act_cols.into_iter().flatten() {
                        for (tr, e) in col_parts[tc].iter().enumerate() {
                            for (dst, src) in
                                got_sums[tr * tiles.columns + tc].edges[1].iter_mut().zip(e)
                            {
                                dst.add(src);
                            }
                        }
                    }

                    for t in 0..tiles.count() {
                        for axis in 0..AXES {
                            for kind in 0..KINDS {
                                let g = got_sums[t].edges[axis][kind];
                                let r = ref_sums[t].edges[axis][kind];
                                assert_eq!(
                                    (g.moved, g.contrast, g.pixels, g.jumped),
                                    (r.moved, r.contrast, r.pixels, r.jumped),
                                    "geom=({width}x{height}, side={side}) repeat={before_equals_now} tile={t} axis={axis} kind={kind}"
                                );
                            }
                        }
                        for p in 0..2 {
                            let g = got_sums[t].stripes[p];
                            let r = ref_sums[t].stripes[p];
                            assert_eq!(
                                (g.changed, g.pixels),
                                (r.changed, r.pixels),
                                "geom=({width}x{height}, side={side}) repeat={before_equals_now} tile={t} pol={p}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn frame_outer_show_matches_tile_outer_stayed_within_all() {
        use super::{
            AROUND_PLACE, Entry, Kept, OWN_PLACE, SERIES, series_floors, stayed_within_all,
        };
        use std::collections::VecDeque;

        let tile_count = super::SHOW_CHUNK_TILES * 2 + 73;
        let floors = series_floors(20 * 65_536);
        let mut frames = VecDeque::new();
        let mut state = 0xdead_beef_cafe_1234_u64;
        let mut next = || -> u64 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            state >> 16
        };

        for f in 1..=24_u32 {
            let mut entries = vec![Entry::default(); tile_count];
            for (t, entry) in entries.iter_mut().enumerate() {
                // Leave chunk 1 mostly empty to test zero-active-tile chunk fast exit.
                if (super::SHOW_CHUNK_TILES..super::SHOW_CHUNK_TILES + 128).contains(&t) {
                    continue;
                }
                let r = next() % 20;
                if r == 0 {
                    entry.axis = NO_AXIS;
                    continue;
                }
                entry.axis = u8::from(r % 5 == 0);
                for s in 0..SERIES {
                    entry.known[s] = match next() % 10 {
                        0 => Known::Absent,
                        1 => Known::Unmeasured,
                        2 => Known::Jumped,
                        _ => Known::Value,
                    };
                    let span = match s {
                        0 | 1 => OWN_PLACE,
                        3 => AROUND_PLACE,
                        _ => 20 * 65_536,
                    };
                    // Pick values near the floor boundary (both inside and outside).
                    let bound = u64::try_from(span + 200).expect("pos");
                    let step =
                        i32::try_from(i64::try_from(next() % bound).expect("i64") - (span / 2))
                            .expect("i32");
                    entry.at[s] = step;
                }
            }
            frames.push_back(Kept {
                number: f,
                tiles: entries,
            });
        }

        let newest = &frames.back().expect("non-empty").tiles;
        let mut got = vec![[true; SERIES]; tile_count];
        for (chunk_idx, chunk) in got.chunks_mut(super::SHOW_CHUNK_TILES).enumerate() {
            let base = chunk_idx * super::SHOW_CHUNK_TILES;
            super::show_chunk_frame_outer(&frames, newest, base, chunk, floors);
        }

        for t in 0..tile_count {
            let expected = if newest[t].axis == NO_AXIS {
                [false; SERIES]
            } else {
                stayed_within_all(&frames, t, floors)
            };
            assert_eq!(got[t], expected, "tile {t} frame-outer show mismatch");
        }
    }

    #[test]
    fn stillness_defers_working_buffers_until_first_observation() {
        let width = 32;
        let height = 32;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let mut stillness = Stillness::new(tiles, width, pixels, grey());
        assert_eq!(stillness.held.capacity(), 0);
        assert_eq!(stillness.sums.capacity(), 0);
        assert_eq!(stillness.around.capacity(), 0);
        assert_eq!(stillness.now_chunk_gen.capacity(), 0);
        assert_eq!(stillness.still().len(), tiles.count());

        let map = vec![MapPixel::default(); pixels];
        let last = vec![0_u32; pixels];
        let luminance = vec![0_u32; pixels];
        stillness.observe(
            Observed {
                number: 1,
                map: &map,
                last: &last,
                gap_from: 1,
                memory_from: 1,
                luminance: &luminance,
                least_change: 1,
            },
            &Bands::new(width),
        );
        assert_eq!(stillness.held.len(), pixels);
        assert_eq!(stillness.sums.len(), tiles.count());

        stillness.release_pass1_buffers();
        assert_eq!(stillness.held.capacity(), 0);
        assert_eq!(stillness.sums.capacity(), 0);
        assert_eq!(stillness.around.capacity(), 0);
        assert_eq!(stillness.now_chunk_gen.capacity(), 0);
    }
}
