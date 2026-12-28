//! The frame: the one input type of the analysis.
//!
//! A decoder, a test generator or a browser front end builds frames, and the
//! analysis reads nothing else. `Frame::new` checks a frame once, so the
//! stages after it can rely on plane sizes and sample values without checking
//! again.

use core::fmt;
use core::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use crate::colour::{ColourDescription, Matrix, Transfer};

/// The number of bits per sample, from 8 to 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BitDepth(u8);

impl BitDepth {
    /// The lowest bit depth a frame can have.
    pub const MIN: u8 = 8;
    /// The highest bit depth a frame can have: a sample is stored in 16 bits.
    pub const MAX: u8 = 16;

    /// Accepts a bit depth from [`Self::MIN`] to [`Self::MAX`].
    ///
    /// # Errors
    ///
    /// [`FrameError::UnsupportedBitDepth`] for any other depth.
    pub fn new(bits: u8) -> Result<Self, FrameError> {
        if (Self::MIN..=Self::MAX).contains(&bits) {
            Ok(Self(bits))
        } else {
            Err(FrameError::UnsupportedBitDepth(bits))
        }
    }

    /// The number of bits per sample.
    #[must_use]
    pub fn bits(self) -> u8 {
        self.0
    }

    /// The highest code value a sample of this depth can hold.
    #[must_use]
    pub fn max_code(self) -> u16 {
        u16::MAX >> (Self::MAX - self.0)
    }
}

/// The length of one timestamp tick in seconds, as a fraction above zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeBase {
    numerator: NonZeroU32,
    denominator: NonZeroU32,
}

impl TimeBase {
    /// A time base of `numerator / denominator` seconds per tick.
    ///
    /// # Errors
    ///
    /// [`FrameError::ZeroTimeBase`] when either number is 0.
    pub fn new(numerator: u32, denominator: u32) -> Result<Self, FrameError> {
        match (NonZeroU32::new(numerator), NonZeroU32::new(denominator)) {
            (Some(numerator), Some(denominator)) => Ok(Self {
                numerator,
                denominator,
            }),
            _ => Err(FrameError::ZeroTimeBase),
        }
    }

    /// The numerator of the seconds per tick.
    #[must_use]
    pub fn numerator(self) -> u32 {
        self.numerator.get()
    }

    /// The denominator of the seconds per tick.
    #[must_use]
    pub fn denominator(self) -> u32 {
        self.denominator.get()
    }
}

/// When a frame is shown: `pts` ticks of `time_base` seconds each.
///
/// Both stay integers. Rounding to a floating-point number of seconds would
/// move a frame across the edge of a one-second window on some frame rates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timestamp {
    /// The presentation timestamp in ticks.
    pub pts: i64,
    /// The length of one tick.
    pub time_base: TimeBase,
}

/// Whether a frame holds one picture or two interlaced fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOrder {
    /// One picture taken at one time.
    Progressive,
    /// Two fields, the one with the top line first in time.
    TopFieldFirst,
    /// Two fields, the one with the second line first in time.
    BottomFieldFirst,
}

/// How many pixels share one chroma sample of a Y'CbCr frame.
/// The block sizes also determine partial edge planes and sample repetition; see
/// `docs/adr/0246-read-additional-chroma-layouts-with-sample-repetition.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromaSubsampling {
    /// 4:4:4, one chroma sample per pixel.
    Cs444,
    /// 4:2:2, one chroma sample per two pixels of a row.
    Cs422,
    /// 4:2:0, one chroma sample per two by two pixels.
    Cs420,
    /// 4:1:1, one chroma sample per four pixels of a row.
    Cs411,
    /// 4:1:0, one chroma sample per four by four pixels.
    Cs410,
    /// 4:4:0, one chroma sample per two pixels of a column.
    Cs440,
}

impl ChromaSubsampling {
    /// How often the frame's width halves to give the chroma width: 0, 1 or 2.
    #[must_use]
    pub fn horizontal_shift(self) -> u32 {
        match self {
            Self::Cs444 | Self::Cs440 => 0,
            Self::Cs422 | Self::Cs420 => 1,
            Self::Cs411 | Self::Cs410 => 2,
        }
    }

    /// How often the frame's height halves to give the chroma height: 0, 1 or 2.
    #[must_use]
    pub fn vertical_shift(self) -> u32 {
        match self {
            Self::Cs444 | Self::Cs422 | Self::Cs411 => 0,
            Self::Cs420 | Self::Cs440 => 1,
            Self::Cs410 => 2,
        }
    }

    /// The width and height of a chroma plane. An odd size rounds up, so the
    /// last column and row have a chroma sample of their own.
    pub(crate) fn chroma_size(self, width: usize, height: usize) -> (usize, usize) {
        (
            width.div_ceil(1 << self.horizontal_shift()),
            height.div_ceil(1 << self.vertical_shift()),
        )
    }
}

/// The samples of a frame, row by row from the top left, without padding.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pixels {
    /// Three samples per pixel in the order R', G', B'.
    PackedRgb(Vec<u16>),
    /// One plane per component, 16-bit samples.
    PlanarYCbCr {
        /// How the chroma planes are subsampled.
        subsampling: ChromaSubsampling,
        /// Luma, one sample per pixel.
        y: Vec<u16>,
        /// Blue-difference chroma.
        cb: Vec<u16>,
        /// Red-difference chroma.
        cr: Vec<u16>,
    },
    /// One plane per component, native 8-bit samples.
    PlanarYCbCr8 {
        /// How the chroma planes are subsampled.
        subsampling: ChromaSubsampling,
        /// Luma, one byte per pixel.
        y: Vec<u8>,
        /// Blue-difference chroma.
        cb: Vec<u8>,
        /// Red-difference chroma.
        cr: Vec<u8>,
    },
}

/// A plane of samples, named in errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    /// The packed R'G'B' samples.
    Rgb,
    /// The luma plane of a Y'CbCr frame.
    Luma,
    /// The blue-difference chroma plane.
    Cb,
    /// The red-difference chroma plane.
    Cr,
}

impl fmt::Display for Plane {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Rgb => "R'G'B'",
            Self::Luma => "luma",
            Self::Cb => "Cb",
            Self::Cr => "Cr",
        })
    }
}

/// What stays the same for every frame of a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameFormat {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The bits per sample.
    pub bit_depth: BitDepth,
    /// How the stored values relate to light.
    pub colour: ColourDescription,
    /// Whether frames are progressive or interlaced.
    pub field_order: FieldOrder,
}

/// One decoded picture with its timestamp and colour description.
///
/// The fields are private so that every frame has passed [`Frame::new`]. Why
/// a frame owns 16-bit samples:
/// `docs/adr/0059-frames-own-their-samples-as-16-bit-values-and-are-checked-once.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    format: FrameFormat,
    /// The format's width and height as plane indices.
    width: usize,
    height: usize,
    timestamp: Timestamp,
    pixels: Pixels,
    stripe_lines: Option<Arc<StripeLines>>,
    home: Home,
}

/// The pool that gets the planes of a frame back. It says nothing about the picture, so frames
/// that differ only here are equal.
#[derive(Clone, Debug)]
struct Home(Option<PlanePool>);

impl PartialEq for Home {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Home {}

/// Whoever drops a frame last returns its planes, so no reader of a shared frame has to.
impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(pool) = self.home.0.take() {
            pool.put_pixels(self.take_pixels());
        }
    }
}

/// The rows and columns of a frame in which the pattern check reads it, where some were repeated to
/// stretch the picture.
///
/// Which rows and columns are repeated decides how large an area of single lines is, and whether
/// fine stripes that slant stay one pattern. No choice serves both. So a frame holds the picture for the
/// areas of flashes, and this says where in it the picture for the patterns is. Why:
/// `docs/adr/0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripeLines {
    columns: Vec<usize>,
    rows: Vec<usize>,
}

impl StripeLines {
    /// A picture whose pixel in column `x` of row `y` is the one in column `columns[x]` of row
    /// `rows[y]` of the frame.
    #[must_use]
    pub fn new(columns: Vec<usize>, rows: Vec<usize>) -> Self {
        Self { columns, rows }
    }

    /// The column of the frame at each column of the picture.
    #[must_use]
    pub fn columns(&self) -> &[usize] {
        &self.columns
    }

    /// The row of the frame at each row of the picture.
    #[must_use]
    pub fn rows(&self) -> &[usize] {
        &self.rows
    }

    /// The picture whose lines these are, from a plane of the frame.
    pub(crate) fn picture<T: Copy>(&self, plane: &[T]) -> Vec<T> {
        let mut picture = Vec::with_capacity(plane.len());
        let width = self.columns.len();
        for &row in &self.rows {
            let row = &plane[row * width..][..width];
            picture.extend(self.columns.iter().map(|&column| row[column]));
        }
        picture
    }
}

impl Frame {
    /// Checks the samples against the format and builds the frame.
    ///
    /// # Errors
    ///
    /// A [`FrameError`] when the frame is empty, a plane has the wrong size,
    /// a sample exceeds the bit depth, or the matrix does not fit the layout or transfer.
    pub fn new(
        format: FrameFormat,
        timestamp: Timestamp,
        pixels: Pixels,
    ) -> Result<Self, FrameError> {
        if format.width == 0 || format.height == 0 {
            return Err(FrameError::EmptyFrame);
        }
        let width = usize::try_from(format.width).map_err(|_| FrameError::TooLarge)?;
        let height = usize::try_from(format.height).map_err(|_| FrameError::TooLarge)?;
        let max = format.bit_depth.max_code();
        let matrix = format.colour.matrix;
        if matrix == Matrix::Bt2020Constant && format.colour.transfer != Transfer::SdrVideo {
            return Err(FrameError::ConstantLuminanceTransfer {
                transfer: format.colour.transfer,
            });
        }
        match &pixels {
            Pixels::PackedRgb(samples) => {
                if matrix != Matrix::Identity {
                    return Err(FrameError::MatrixMismatch { matrix });
                }
                let expected = sample_count(width, height)?
                    .checked_mul(RGB_COMPONENTS)
                    .ok_or(FrameError::TooLarge)?;
                check_plane(Plane::Rgb, samples, expected, max)?;
            }
            Pixels::PlanarYCbCr {
                subsampling,
                y,
                cb,
                cr,
            } => {
                if matrix == Matrix::Identity {
                    return Err(FrameError::MatrixMismatch { matrix });
                }
                let (chroma_width, chroma_height) = subsampling.chroma_size(width, height);
                let chroma = sample_count(chroma_width, chroma_height)?;
                check_plane(Plane::Luma, y, sample_count(width, height)?, max)?;
                check_plane(Plane::Cb, cb, chroma, max)?;
                check_plane(Plane::Cr, cr, chroma, max)?;
            }
            Pixels::PlanarYCbCr8 {
                subsampling,
                y,
                cb,
                cr,
            } => {
                if matrix == Matrix::Identity {
                    return Err(FrameError::MatrixMismatch { matrix });
                }
                let (chroma_width, chroma_height) = subsampling.chroma_size(width, height);
                let chroma = sample_count(chroma_width, chroma_height)?;
                // Every `u8` sample is <= 255 <= `BitDepth::max_code()`, so only plane lengths
                // need checking.
                check_plane_len(Plane::Luma, y.len(), sample_count(width, height)?)?;
                check_plane_len(Plane::Cb, cb.len(), chroma)?;
                check_plane_len(Plane::Cr, cr.len(), chroma)?;
            }
        }
        Ok(Self {
            format,
            width,
            height,
            timestamp,
            pixels,
            stripe_lines: None,
            home: Home(None),
        })
    }

    /// This frame, whose picture for the pattern check has the rows and columns `lines`.
    ///
    /// # Errors
    ///
    /// [`FrameError::StripeLines`] when that picture has another size than the frame or a line the
    /// frame does not have.
    pub fn with_stripe_lines(mut self, lines: Arc<StripeLines>) -> Result<Self, FrameError> {
        let fit =
            |lines: &[usize], count| lines.len() == count && lines.iter().all(|&line| line < count);
        if !fit(&lines.columns, self.width) || !fit(&lines.rows, self.height) {
            return Err(FrameError::StripeLines);
        }
        self.stripe_lines = Some(lines);
        Ok(self)
    }

    /// The rows and columns in which the pattern check reads the frame, where it does not read the
    /// frame as it is.
    #[must_use]
    pub fn stripe_lines(&self) -> Option<&Arc<StripeLines>> {
        self.stripe_lines.as_ref()
    }

    /// The frame, whose planes go back to `pool` when it is dropped.
    #[must_use]
    pub fn returning_to(mut self, pool: &PlanePool) -> Self {
        self.home = Home(Some(pool.clone()));
        self
    }

    /// The size, bit depth, colour description and field order.
    #[must_use]
    pub fn format(&self) -> &FrameFormat {
        &self.format
    }

    /// When the frame is shown.
    #[must_use]
    pub fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// The samples.
    #[must_use]
    pub fn pixels(&self) -> &Pixels {
        &self.pixels
    }

    /// The width in pixels, as an index into a row.
    pub(crate) fn width(&self) -> usize {
        self.width
    }

    /// The height in pixels, as an index into the rows.
    pub(crate) fn height(&self) -> usize {
        self.height
    }

    /// Consumes the frame and returns its owned sample buffers.
    #[must_use]
    pub fn into_pixels(mut self) -> Pixels {
        self.home = Home(None);
        self.take_pixels()
    }

    fn take_pixels(&mut self) -> Pixels {
        std::mem::replace(&mut self.pixels, Pixels::PackedRgb(Vec::new()))
    }
}

/// Bounded pool of reusable sample planes shared between the decoders of a file and its frames
/// so decoded frames recycle warm virtual memory instead of triggering per-frame `mmap`/`munmap`.
/// Clones share their planes.
#[derive(Clone, Default)]
pub struct PlanePool {
    buffers: Arc<Mutex<Vec<Vec<u16>>>>,
    buffers_u8: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl fmt::Debug for PlanePool {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PlanePool").finish_non_exhaustive()
    }
}

impl PlanePool {
    const MAX_CACHED: usize = 48;

    /// Creates an empty plane pool.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The frames not dropped yet whose planes come back here. Clones of the pool count too.
    #[cfg(test)]
    pub(crate) fn frames_out(&self) -> usize {
        Arc::strong_count(&self.buffers) - 1
    }

    /// Drops all cached plane buffers so idle Pass-1 frames do not stay resident across replay.
    pub fn clear(&self) {
        let mut guard = self
            .buffers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.clear();
        guard.shrink_to_fit();
        drop(guard);
        let mut guard_u8 = self
            .buffers_u8
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard_u8.clear();
        guard_u8.shrink_to_fit();
    }

    /// Returns a cleared buffer with capacity at least `len`, reusing a pooled one when available.
    #[must_use]
    pub fn take(&self, len: usize) -> Vec<u16> {
        take_from(&self.buffers, len)
    }

    /// Returns a cleared byte buffer with capacity at least `len`, reusing a pooled one when available.
    #[must_use]
    pub fn take_u8(&self, len: usize) -> Vec<u8> {
        take_from(&self.buffers_u8, len)
    }

    /// Returns a sample plane buffer to the pool. A full pool frees its oldest one for it.
    pub fn put(&self, buf: Vec<u16>) {
        put_into(&self.buffers, buf);
    }

    /// Returns a byte sample plane buffer to the pool. A full pool frees its oldest one for it.
    pub fn put_u8(&self, buf: Vec<u8>) {
        put_into(&self.buffers_u8, buf);
    }

    fn put_pixels(&self, pixels: Pixels) {
        match pixels {
            Pixels::PackedRgb(samples) => self.put(samples),
            Pixels::PlanarYCbCr { y, cb, cr, .. } => {
                self.put(y);
                self.put(cb);
                self.put(cr);
            }
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                self.put_u8(y);
                self.put_u8(cb);
                self.put_u8(cr);
            }
        }
    }
}

/// The smallest buffer that fits, so that a small plane doesn't take the memory of a large one.
fn take_from<T>(buffers: &Mutex<Vec<Vec<T>>>, len: usize) -> Vec<T> {
    let mut waiting = buffers
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let fitting = waiting
        .iter()
        .enumerate()
        .filter(|(_, buf)| (len..=len.saturating_mul(2)).contains(&buf.capacity()))
        .min_by_key(|(_, buf)| buf.capacity())
        .map(|(place, _)| place);
    if let Some(place) = fitting {
        return waiting.remove(place);
    }
    drop(waiting);
    Vec::with_capacity(len)
}

/// Keeps `buf` behind the buffers that came before it. Planes of a size that nobody asks for any
/// more leave the pool that way.
fn put_into<T>(buffers: &Mutex<Vec<Vec<T>>>, mut buf: Vec<T>) {
    if buf.capacity() == 0 {
        return;
    }
    buf.clear();
    let mut waiting = buffers
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let oldest = (waiting.len() >= PlanePool::MAX_CACHED).then(|| waiting.remove(0));
    waiting.push(buf);
    drop(waiting);
    drop(oldest);
}

/// The samples per pixel of packed R'G'B'.
pub(crate) const RGB_COMPONENTS: usize = 3;

fn sample_count(width: usize, height: usize) -> Result<usize, FrameError> {
    width.checked_mul(height).ok_or(FrameError::TooLarge)
}

fn check_plane_len(plane: Plane, found: usize, expected: usize) -> Result<(), FrameError> {
    if found != expected {
        return Err(FrameError::PlaneSize {
            plane,
            expected,
            found,
        });
    }
    Ok(())
}

fn check_plane(plane: Plane, samples: &[u16], expected: usize, max: u16) -> Result<(), FrameError> {
    check_plane_len(plane, samples.len(), expected)?;
    // A maximum reduces in parallel across samples. Only an invalid plane needs
    // a second pass to identify the first out-of-range value for its diagnostic.
    if max == u16::MAX
        || samples
            .iter()
            .copied()
            .max()
            .is_none_or(|value| value <= max)
    {
        return Ok(());
    }
    match samples.iter().copied().find(|&sample| sample > max) {
        Some(value) => Err(FrameError::SampleOutOfRange { plane, value, max }),
        None => Ok(()),
    }
}

/// Why a frame, a bit depth or a time base was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The bit depth is outside 8 to 16.
    UnsupportedBitDepth(u8),
    /// The time base has a numerator or a denominator of 0.
    ZeroTimeBase,
    /// The width or the height is 0.
    EmptyFrame,
    /// The number of samples does not fit the address space of this platform.
    TooLarge,
    /// A plane does not hold the number of samples the format needs.
    PlaneSize {
        /// The plane with the wrong size.
        plane: Plane,
        /// The number of samples the format needs.
        expected: usize,
        /// The number of samples the plane holds.
        found: usize,
    },
    /// A sample is above the highest code value of the bit depth.
    SampleOutOfRange {
        /// The plane that holds the sample.
        plane: Plane,
        /// The sample.
        value: u16,
        /// The highest code value of the bit depth.
        max: u16,
    },
    /// Constant-luminance reconstruction requires the SDR-video transfer group.
    ConstantLuminanceTransfer {
        /// The incompatible display-transfer group.
        transfer: Transfer,
    },
    /// A matrix that does not describe the supplied pixel layout.
    MatrixMismatch {
        /// The matrix of the colour description.
        matrix: Matrix,
    },
    /// The rows and columns for the pattern check are not as many as those of the frame, or one lies
    /// outside it.
    StripeLines,
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnsupportedBitDepth(bits) => write!(
                formatter,
                "a bit depth of {bits} is not supported; frames have {} to {} bits per sample",
                BitDepth::MIN,
                BitDepth::MAX
            ),
            Self::ZeroTimeBase => {
                formatter.write_str("a time base needs a numerator and a denominator above 0")
            }
            Self::EmptyFrame => formatter.write_str("a frame needs a width and a height above 0"),
            Self::TooLarge => {
                formatter.write_str("the frame holds more samples than this platform can address")
            }
            Self::PlaneSize {
                plane,
                expected,
                found,
            } => write!(
                formatter,
                "the {plane} plane holds {found} samples where the frame's size needs {expected}"
            ),
            Self::SampleOutOfRange { plane, value, max } => write!(
                formatter,
                "the {plane} plane holds the sample {value}, above the highest code value {max} of its bit depth"
            ),
            Self::ConstantLuminanceTransfer { transfer } => write!(
                formatter,
                "cannot construct constant-luminance frame \"{transfer}\": expected SDR video with a BT.709-family reconstruction curve"
            ),
            Self::MatrixMismatch {
                matrix: Matrix::Identity,
            } => {
                formatter.write_str("a Y'CbCr frame needs a Y'CbCr matrix, not the identity matrix")
            }
            Self::MatrixMismatch { matrix } => write!(
                formatter,
                "an R'G'B' frame needs the identity matrix, not {matrix}"
            ),
            Self::StripeLines => formatter.write_str(
                "the rows and columns for the pattern check do not fit the size of the frame",
            ),
        }
    }
}

impl core::error::Error for FrameError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{Primaries, Range};

    /// A frame of 2 by 2 pixels whose planes come from `pool`.
    fn frame_from(pool: &PlanePool, bits: u8) -> Frame {
        let format = FrameFormat {
            width: 2,
            height: 2,
            bit_depth: BitDepth::new(bits).expect("a bit depth"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let timestamp = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).expect("a time base"),
        };
        let subsampling = ChromaSubsampling::Cs420;
        let pixels = if bits == 8 {
            let plane = |len| {
                let mut plane = pool.take_u8(len);
                plane.resize(len, 100);
                plane
            };
            Pixels::PlanarYCbCr8 {
                subsampling,
                y: plane(4),
                cb: plane(1),
                cr: plane(1),
            }
        } else {
            let plane = |len| {
                let mut plane = pool.take(len);
                plane.resize(len, 100);
                plane
            };
            Pixels::PlanarYCbCr {
                subsampling,
                y: plane(4),
                cb: plane(1),
                cr: plane(1),
            }
        };
        Frame::new(format, timestamp, pixels).expect("a frame")
    }

    /// The planes of 16 and of 8 bits that wait in `pool`.
    fn waiting(pool: &PlanePool) -> [usize; 2] {
        [
            pool.buffers.lock().expect("no panic").len(),
            pool.buffers_u8.lock().expect("no panic").len(),
        ]
    }

    #[test]
    fn the_last_holder_of_a_shared_frame_returns_its_planes() {
        for (bits, returned) in [(8, [0, 3]), (10, [3, 0])] {
            let pool = PlanePool::new();
            let first = Arc::new(frame_from(&pool, bits).returning_to(&pool));
            let second = Arc::clone(&first);
            drop(first);
            assert_eq!(waiting(&pool), [0, 0], "{bits} bits, one holder left");
            drop(second);
            assert_eq!(waiting(&pool), returned, "{bits} bits, no holder left");
            let next = frame_from(&pool, bits);
            assert_eq!(waiting(&pool), [0, 0], "{bits} bits, planes in use again");
            drop(next);
            assert_eq!(waiting(&pool), [0, 0], "{bits} bits, a frame of no pool");
        }
    }

    #[test]
    fn a_plane_takes_the_smallest_memory_that_fits() {
        let pool = PlanePool::new();
        pool.put(Vec::with_capacity(200));
        pool.put(Vec::with_capacity(100));
        assert_eq!(pool.take(100).capacity(), 100);
        assert_eq!(pool.take(100).capacity(), 200);
    }

    #[test]
    fn a_full_pool_frees_planes_of_an_earlier_size() {
        let pool = PlanePool::new();
        for _ in 0..PlanePool::MAX_CACHED {
            pool.put_u8(Vec::with_capacity(4_000));
        }
        pool.put_u8(Vec::with_capacity(1_000));
        assert_eq!(waiting(&pool), [0, PlanePool::MAX_CACHED]);
        let _reused = pool.take_u8(1_000);
        assert_eq!(waiting(&pool), [0, PlanePool::MAX_CACHED - 1]);
    }

    #[test]
    fn samples_taken_out_of_a_frame_stay_with_the_taker() {
        let pool = PlanePool::new();
        let pixels = frame_from(&pool, 8).returning_to(&pool).into_pixels();
        assert_eq!(waiting(&pool), [0, 0]);
        assert_eq!(&pixels, frame_from(&pool, 8).pixels());
    }

    #[test]
    fn the_pool_of_a_frame_does_not_count_when_frames_are_compared() {
        let pool = PlanePool::new();
        assert_eq!(
            frame_from(&pool, 8).returning_to(&pool),
            frame_from(&pool, 8)
        );
    }

    #[test]
    fn plane_pool_clear_drops_cached_buffers() {
        let pool = PlanePool::new();
        let u16_buf = vec![0_u16; 64];
        let u16_ptr = u16_buf.as_ptr();
        let u8_buf = vec![0_u8; 64];
        let u8_ptr = u8_buf.as_ptr();
        pool.put(u16_buf);
        pool.put_u8(u8_buf);

        let reused_u16 = pool.take(64);
        assert_eq!(reused_u16.as_ptr(), u16_ptr);
        pool.put(reused_u16);
        let reused_u8 = pool.take_u8(64);
        assert_eq!(reused_u8.as_ptr(), u8_ptr);
        pool.put_u8(reused_u8);

        pool.clear();
        assert_eq!(waiting(&pool), [0, 0]);
    }
}
