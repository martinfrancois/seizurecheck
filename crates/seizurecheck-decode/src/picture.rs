//! Reads the samples of a decoded picture into the planes of a core frame.
//!
//! One reader serves every pixel format. It follows FFmpeg's own description of the format:
//! which plane holds a component, how many bytes lie between two samples, which bits of the
//! word are the sample. A format that description cannot place in a frame is refused by name.
//! Why: `docs/adr/0074-pixel-formats-are-read-through-ffmpegs-own-description.md`.
//!
//! No sample is converted. A picture with transparency is the one exception: it is put on an
//! opaque backdrop, because a frame has no place for opacity. Why:
//! `docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md`.

use seizurecheck_core::colour::Range;
use seizurecheck_core::frame::{BitDepth, ChromaSubsampling, Pixels, PlanePool};

use crate::colour::Components;
use crate::error::DecodeError;
use crate::ffi::{Component, Layout, Picture, flag};

/// What a viewer sees behind the transparent parts of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// White, the page colour of a web browser.
    #[default]
    White,
    /// Black, which most video players show.
    Black,
}

/// The code values that stand in for a fully transparent pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BackdropLevels {
    /// R', G', B' or Y'.
    level: u16,
    /// Cb and Cr: no colour.
    neutral: u16,
}

impl BackdropLevels {
    /// The levels of a backdrop in frames of this range and depth.
    pub(crate) fn new(backdrop: Backdrop, range: Range, bit_depth: BitDepth) -> Self {
        Self {
            level: match backdrop {
                Backdrop::White => range.white(bit_depth),
                Backdrop::Black => range.black(bit_depth),
            },
            neutral: 1 << (bit_depth.bits() - 1),
        }
    }

    /// The level of R', G', B' or Y'.
    pub(crate) const fn level(self) -> u16 {
        self.level
    }

    /// The level of Cb and Cr.
    pub(crate) const fn neutral(self) -> u16 {
        self.neutral
    }
}

/// How the bytes of a sample form its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word {
    Byte,
    LittleEndian,
    BigEndian,
}

/// Reads one component of a pixel format out of the rows of its plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reader {
    plane: usize,
    step: usize,
    offset: usize,
    shift: u32,
    mask: u16,
    word: Word,
}

impl Reader {
    fn new(component: Component, big_endian: bool) -> Self {
        Self {
            plane: component.plane,
            step: component.step,
            offset: component.offset,
            shift: component.shift,
            mask: u16::MAX >> (u16::BITS - component.depth),
            // FFmpeg's rule: a sample that fits a byte with its shift is read as one byte.
            word: if component.shift + component.depth <= u8::BITS {
                Word::Byte
            } else if big_endian {
                Word::BigEndian
            } else {
                Word::LittleEndian
            },
        }
    }

    /// The bytes a row must have to hold `count` samples.
    fn bytes_for(&self, count: usize) -> usize {
        let word = match self.word {
            Word::Byte => 1,
            Word::LittleEndian | Word::BigEndian => 2,
        };
        match count {
            0 => 0,
            count => self.offset + (count - 1) * self.step + word,
        }
    }

    fn value(&self, word: u16) -> u16 {
        (word >> self.shift) & self.mask
    }

    /// Sample `x` of a row.
    fn sample(&self, row: &[u8], x: usize) -> u16 {
        let at = self.offset + x * self.step;
        self.value(match self.word {
            Word::Byte => u16::from(row[at]),
            Word::LittleEndian => u16::from_le_bytes([row[at], row[at + 1]]),
            Word::BigEndian => u16::from_be_bytes([row[at], row[at + 1]]),
        })
    }

    /// Whether this component is stored as contiguous unshifted 8-bit bytes starting at byte 0.
    fn is_contiguous_u8(&self) -> bool {
        self.word == Word::Byte
            && self.step == 1
            && self.offset == 0
            && self.shift == 0
            && self.mask == u16::from(u8::MAX)
    }

    /// Appends the first `count` samples of a row.
    fn append(&self, row: &[u8], count: usize, samples: &mut Vec<u16>) {
        let row = &row[self.offset..];
        match self.word {
            Word::Byte if self.step == 1 && self.shift == 0 && self.mask == u16::from(u8::MAX) => {
                samples.extend(row[..count].iter().copied().map(u16::from));
            }
            Word::Byte => samples.extend(
                row.iter()
                    .step_by(self.step)
                    .take(count)
                    .map(|&byte| self.value(u16::from(byte))),
            ),
            Word::LittleEndian => samples.extend(
                row.chunks(self.step)
                    .take(count)
                    .map(|word| self.value(u16::from_le_bytes([word[0], word[1]]))),
            ),
            Word::BigEndian => samples.extend(
                row.chunks(self.step)
                    .take(count)
                    .map(|word| self.value(u16::from_be_bytes([word[0], word[1]]))),
            ),
        }
    }
}

/// What the samples of a pixel format are, and where they sit.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Samples {
    /// R', G' and B'.
    Rgb([Reader; 3]),
    /// Y', Cb and Cr.
    YCbCr([Reader; 3], ChromaSubsampling),
    /// One component without colour.
    Grey(Reader),
    /// An index into 256 colours.
    Palette(Reader),
}

/// How to read one pixel format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    name: String,
    bit_depth: BitDepth,
    samples: Samples,
    alpha: Option<Reader>,
}

/// What every picture of a file is read into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The picture's width and height in pixels, neither of which may be 0.
    pub(crate) size: (usize, usize),
    /// Whether a grey picture becomes a frame of equal R', G' and B'. Otherwise it becomes
    /// Y'CbCr with chroma planes that hold no colour.
    pub(crate) grey_is_rgb: bool,
    /// What a pixel that is not opaque is shown over.
    pub(crate) backdrop: BackdropLevels,
}

/// The samples of a picture, and whether any of its pixels was not opaque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) pixels: Pixels,
    pub(crate) transparent: bool,
}

/// A palette holds 256 colours of four bytes.
const PALETTE_ENTRY_BYTES: usize = 4;

/// The value of a sample with opacity `alpha` over a backdrop, rounded to the nearest code
/// value. Straight alpha: the sample is not multiplied by the opacity yet.
fn composite(sample: u16, alpha: u16, backdrop: u16, max: u16) -> u16 {
    let (sample, alpha, backdrop, max) = (
        u64::from(sample),
        u64::from(alpha),
        u64::from(backdrop),
        u64::from(max),
    );
    let mixed = (sample * alpha + backdrop * (max - alpha) + max / 2) / max;
    u16::try_from(mixed).expect("a mix of two code values is a code value")
}

impl Plan {
    /// Works out how to read a pixel format, or names what about it has no place in a frame.
    pub(crate) fn new(layout: &Layout) -> Result<Self, DecodeError> {
        let refuse = |reason| DecodeError::UnsupportedPixelFormat {
            format: layout.name.clone(),
            reason,
        };
        let refused_flags = [
            (
                flag::HARDWARE,
                "pictures in the memory of a graphics device",
            ),
            (flag::BITSTREAM, "samples that are not whole bytes"),
            (flag::BAYER, "one colour per pixel in a Bayer mosaic"),
            (flag::FLOAT, "floating-point samples"),
            (flag::XYZ, "CIE XYZ components"),
        ];
        if let Some((_, reason)) = refused_flags
            .into_iter()
            .find(|(flag, _)| layout.flags & flag != 0)
        {
            return Err(refuse(reason));
        }
        let Some(first) = layout.components.first() else {
            return Err(refuse("no components"));
        };
        if layout
            .components
            .iter()
            .any(|component| component.depth != first.depth)
        {
            return Err(refuse("components of different bit depths"));
        }
        let bit_depth = u8::try_from(first.depth)
            .ok()
            .and_then(|depth| BitDepth::new(depth).ok())
            .ok_or_else(|| {
                refuse(if first.depth < u32::from(BitDepth::MIN) {
                    "fewer than 8 bits per sample"
                } else {
                    "more than 16 bits per sample"
                })
            })?;
        if layout
            .components
            .iter()
            .any(|component| component.shift + component.depth > u16::BITS || component.step == 0)
        {
            return Err(refuse("samples that do not fit 16-bit words"));
        }
        // This packed format alternates luma byte steps, which its descriptor cannot express.
        // Why: `docs/adr/0246-read-additional-chroma-layouts-with-sample-repetition.md`.
        if layout.name == "uyyvyy411" {
            return Err(refuse(
                "packed 4:1:1 whose luma samples do not have a constant byte step",
            ));
        }
        let big_endian = layout.flags & flag::BIG_ENDIAN != 0;
        let reader = |index: usize| Reader::new(layout.components[index], big_endian);
        if layout.flags & flag::PALETTE != 0 {
            return Ok(Self {
                name: layout.name.clone(),
                bit_depth,
                samples: Samples::Palette(reader(0)),
                alpha: None,
            });
        }
        let has_alpha = layout.flags & flag::ALPHA != 0;
        let colours = layout.components.len() - usize::from(has_alpha);
        let rgb = layout.flags & flag::RGB != 0;
        let samples = match (colours, rgb) {
            (3, true) => Samples::Rgb([reader(0), reader(1), reader(2)]),
            (3, false) => {
                let subsampling = match layout.chroma_shift {
                    (0, 0) => ChromaSubsampling::Cs444,
                    (1, 0) => ChromaSubsampling::Cs422,
                    (1, 1) => ChromaSubsampling::Cs420,
                    (2, 0) => ChromaSubsampling::Cs411,
                    (2, 2) => ChromaSubsampling::Cs410,
                    (0, 1) => ChromaSubsampling::Cs440,
                    _ => return Err(refuse("a chroma layout outside the six supported layouts")),
                };
                // Vertically subsampled chroma must have rows separate from luma.
                if subsampling.vertical_shift() > 0
                    && [1, 2].map(|index| layout.components[index].plane) == [0, 0]
                {
                    return Err(refuse("vertically subsampled chroma in the luma plane"));
                }
                Samples::YCbCr([reader(0), reader(1), reader(2)], subsampling)
            }
            (1, false) => Samples::Grey(reader(0)),
            _ => return Err(refuse("a number of components other than one and three")),
        };
        Ok(Self {
            name: layout.name.clone(),
            bit_depth,
            samples,
            alpha: has_alpha.then(|| reader(colours)),
        })
    }

    /// The bits per sample.
    pub(crate) fn bit_depth(&self) -> BitDepth {
        self.bit_depth
    }

    /// What the components of the format are.
    pub(crate) fn components(&self) -> Components {
        match self.samples {
            Samples::Rgb(_) | Samples::Palette(_) => Components::Rgb,
            Samples::YCbCr(..) => Components::YCbCr,
            Samples::Grey(_) => Components::Grey,
        }
    }

    /// Whether the format stores opacity.
    pub(crate) fn has_alpha(&self) -> bool {
        self.alpha.is_some() || matches!(self.samples, Samples::Palette(_))
    }

    fn unreadable(&self) -> DecodeError {
        DecodeError::UnsupportedPixelFormat {
            format: self.name.clone(),
            reason: "rows shorter than its samples need",
        }
    }

    /// Fails unless every row of the reader's plane holds `count` samples.
    fn fits(&self, picture: &Picture, reader: &Reader, count: usize) -> Result<(), DecodeError> {
        if picture.row(reader.plane, 0).len() < reader.bytes_for(count) {
            return Err(self.unreadable());
        }
        Ok(())
    }

    /// One contiguous 8-bit plane of `width` by `height` byte samples.
    fn plane_u8(
        &self,
        picture: &Picture,
        reader: &Reader,
        width: usize,
        height: usize,
        pool: Option<&PlanePool>,
    ) -> Result<Vec<u8>, DecodeError> {
        self.fits(picture, reader, width)?;
        let len = width * height;
        let mut samples = pool.map_or_else(|| Vec::with_capacity(len), |p| p.take_u8(len));
        for y in 0..height {
            samples.extend_from_slice(&picture.row(reader.plane, y)[..width]);
        }
        Ok(samples)
    }

    /// One plane of `width` by `height` samples.
    fn plane(
        &self,
        picture: &Picture,
        reader: &Reader,
        width: usize,
        height: usize,
        pool: Option<&PlanePool>,
    ) -> Result<Vec<u16>, DecodeError> {
        self.fits(picture, reader, width)?;
        let len = width * height;
        let mut samples = pool.map_or_else(|| Vec::with_capacity(len), |p| p.take(len));
        for y in 0..height {
            reader.append(picture.row(reader.plane, y), width, &mut samples);
        }
        Ok(samples)
    }

    /// Reads a picture, reusing sample buffers from `pool` when provided.
    pub(crate) fn read(
        &self,
        picture: &Picture,
        reading: Reading,
        pool: Option<&PlanePool>,
    ) -> Result<Read, DecodeError> {
        let Reading {
            size,
            grey_is_rgb,
            backdrop,
        } = reading;
        let max = self.bit_depth.max_code();
        let alpha = self
            .alpha
            .map(|reader| self.plane(picture, &reader, size.0, size.1, pool))
            .transpose()?
            // A plane that is opaque everywhere changes nothing.
            .filter(|alpha| alpha.iter().any(|&opacity| opacity != max));
        let opacity = alpha.as_deref();
        let (pixels, transparent) = match &self.samples {
            Samples::Palette(reader) => self.palette(picture, reader, size, backdrop, pool)?,
            Samples::Rgb(readers) => (
                self.rgb(picture, readers, size, opacity, backdrop, pool)?,
                alpha.is_some(),
            ),
            Samples::Grey(reader) => (
                self.grey(picture, reader, size, opacity, grey_is_rgb, backdrop, pool)?,
                alpha.is_some(),
            ),
            Samples::YCbCr(readers, subsampling) => (
                self.ycbcr(
                    picture,
                    readers,
                    *subsampling,
                    size,
                    opacity,
                    backdrop,
                    pool,
                )?,
                alpha.is_some(),
            ),
        };
        if let (Some(alpha), Some(pool)) = (alpha, pool) {
            pool.put(alpha);
        }
        Ok(Read {
            pixels,
            transparent,
        })
    }

    /// The pixels of a palette picture, and whether any of them was not opaque.
    fn palette(
        &self,
        picture: &Picture,
        reader: &Reader,
        (width, height): (usize, usize),
        backdrop: BackdropLevels,
        pool: Option<&PlanePool>,
    ) -> Result<(Pixels, bool), DecodeError> {
        self.fits(picture, reader, width)?;
        let max = self.bit_depth.max_code();
        let palette = picture.palette();
        let len = width * height * 3;
        let mut samples = pool.map_or_else(|| Vec::with_capacity(len), |p| p.take(len));
        let mut transparent = false;
        for y in 0..height {
            let row = picture.row(reader.plane, y);
            for x in 0..width {
                let entry = usize::from(reader.sample(row, x)) * PALETTE_ENTRY_BYTES;
                // FFmpeg stores a colour as one 32-bit number in the byte order of the machine:
                // opacity in the highest byte, then R', G' and B'.
                let [opacity, red, green, blue] = u32::from_ne_bytes([
                    palette[entry],
                    palette[entry + 1],
                    palette[entry + 2],
                    palette[entry + 3],
                ])
                .to_be_bytes()
                .map(u16::from);
                transparent |= opacity != max;
                samples.extend(
                    [red, green, blue]
                        .map(|sample| composite(sample, opacity, backdrop.level, max)),
                );
            }
        }
        Ok((Pixels::PackedRgb(samples), transparent))
    }

    fn rgb(
        &self,
        picture: &Picture,
        readers: &[Reader; 3],
        (width, height): (usize, usize),
        alpha: Option<&[u16]>,
        backdrop: BackdropLevels,
        pool: Option<&PlanePool>,
    ) -> Result<Pixels, DecodeError> {
        for reader in readers {
            self.fits(picture, reader, width)?;
        }
        let max = self.bit_depth.max_code();
        let len = width * height * 3;
        let mut samples = pool.map_or_else(|| Vec::with_capacity(len), |p| p.take(len));
        for y in 0..height {
            let rows = readers.map(|reader| picture.row(reader.plane, y));
            for x in 0..width {
                for (reader, row) in readers.iter().zip(rows) {
                    let sample = reader.sample(row, x);
                    samples.push(match alpha {
                        Some(alpha) => composite(sample, alpha[y * width + x], backdrop.level, max),
                        None => sample,
                    });
                }
            }
        }
        Ok(Pixels::PackedRgb(samples))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "picture, reader, size, optional alpha, grey mode, backdrop and optional plane pool"
    )]
    fn grey(
        &self,
        picture: &Picture,
        reader: &Reader,
        (width, height): (usize, usize),
        alpha: Option<&[u16]>,
        as_rgb: bool,
        backdrop: BackdropLevels,
        pool: Option<&PlanePool>,
    ) -> Result<Pixels, DecodeError> {
        let max = self.bit_depth.max_code();
        let mut luma = self.plane(picture, reader, width, height, pool)?;
        if let Some(alpha) = alpha {
            for (sample, &opacity) in luma.iter_mut().zip(alpha) {
                *sample = composite(*sample, opacity, backdrop.level, max);
            }
        }
        if as_rgb {
            let len = luma.len() * 3;
            let mut samples = pool.map_or_else(|| Vec::with_capacity(len), |p| p.take(len));
            samples.extend(luma.iter().flat_map(|&sample| [sample; 3]));
            if let Some(pool) = pool {
                pool.put(luma);
            }
            return Ok(Pixels::PackedRgb(samples));
        }
        // Use the same sizes when taking and returning the neutral planes.
        let chroma = || {
            let len = width.div_ceil(2) * height.div_ceil(2);
            let mut samples = pool.map_or_else(|| Vec::with_capacity(len), |p| p.take(len));
            samples.resize(len, backdrop.neutral);
            samples
        };
        Ok(Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: luma,
            cb: chroma(),
            cr: chroma(),
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "picture, component readers, subsampling, size, optional alpha, backdrop and optional plane pool"
    )]
    fn ycbcr(
        &self,
        picture: &Picture,
        [luma, blue, red]: &[Reader; 3],
        subsampling: ChromaSubsampling,
        (width, height): (usize, usize),
        alpha: Option<&[u16]>,
        backdrop: BackdropLevels,
        pool: Option<&PlanePool>,
    ) -> Result<Pixels, DecodeError> {
        let max = self.bit_depth.max_code();
        let (shift_x, shift_y) = (subsampling.horizontal_shift(), subsampling.vertical_shift());
        let chroma_width = width.div_ceil(1 << shift_x);
        let chroma_height = height.div_ceil(1 << shift_y);
        if alpha.is_none()
            && self.bit_depth.bits() == 8
            && luma.is_contiguous_u8()
            && blue.is_contiguous_u8()
            && red.is_contiguous_u8()
        {
            let y = self.plane_u8(picture, luma, width, height, pool)?;
            let cb = self.plane_u8(picture, blue, chroma_width, chroma_height, pool)?;
            let cr = self.plane_u8(picture, red, chroma_width, chroma_height, pool)?;
            return Ok(Pixels::PlanarYCbCr8 {
                subsampling,
                y,
                cb,
                cr,
            });
        }
        let mut y = self.plane(picture, luma, width, height, pool)?;
        let mut cb = self.plane(picture, blue, chroma_width, chroma_height, pool)?;
        let mut cr = self.plane(picture, red, chroma_width, chroma_height, pool)?;
        if let Some(alpha) = alpha {
            for (sample, &opacity) in y.iter_mut().zip(alpha) {
                *sample = composite(*sample, opacity, backdrop.level, max);
            }
            for row in 0..chroma_height {
                for column in 0..chroma_width {
                    let opacity = mean_opacity(
                        alpha,
                        width,
                        (column << shift_x)..width.min((column + 1) << shift_x),
                        (row << shift_y)..height.min((row + 1) << shift_y),
                    );
                    let sample = row * chroma_width + column;
                    cb[sample] = composite(cb[sample], opacity, backdrop.neutral, max);
                    cr[sample] = composite(cr[sample], opacity, backdrop.neutral, max);
                }
            }
        }
        Ok(Pixels::PlanarYCbCr {
            subsampling,
            y,
            cb,
            cr,
        })
    }
}

/// The opacity of a chroma sample: the mean over the pixels it covers, rounded to the nearest
/// code value.
fn mean_opacity(
    alpha: &[u16],
    width: usize,
    columns: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
) -> u16 {
    let covered = columns.len() * rows.len();
    let sum: usize = rows
        .flat_map(|row| columns.clone().map(move |column| row * width + column))
        .map(|pixel| usize::from(alpha[pixel]))
        .sum();
    u16::try_from((sum + covered / 2) / covered).expect("a mean of code values is a code value")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn component(plane: usize, step: usize, offset: usize, shift: u32, depth: u32) -> Component {
        Component {
            plane,
            step,
            offset,
            shift,
            depth,
        }
    }

    fn layout(flags: u64, chroma_shift: (u32, u32), components: Vec<Component>) -> Layout {
        Layout {
            name: "test".to_owned(),
            flags,
            chroma_shift,
            components,
        }
    }

    fn planar(depth: u32) -> Vec<Component> {
        let step = if depth > 8 { 2 } else { 1 };
        (0..3)
            .map(|plane| component(plane, step, 0, 0, depth))
            .collect()
    }

    fn reason(layout: &Layout) -> &'static str {
        match Plan::new(layout) {
            Err(DecodeError::UnsupportedPixelFormat { format, reason }) => {
                assert_eq!(format, "test");
                reason
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn depths_from_8_to_16_bits_are_read_and_others_are_refused() {
        for depth in 8..=16 {
            let plan = Plan::new(&layout(0, (1, 1), planar(depth))).unwrap();
            assert_eq!(u32::from(plan.bit_depth().bits()), depth);
            assert_eq!(plan.components(), Components::YCbCr);
            assert!(!plan.has_alpha());
        }
        assert_eq!(
            reason(&layout(0, (1, 1), planar(7))),
            "fewer than 8 bits per sample"
        );
        assert_eq!(
            reason(&layout(0, (1, 1), planar(17))),
            "more than 16 bits per sample"
        );
    }

    #[test]
    fn components_of_different_depths_are_refused() {
        // The layout of rgb565: 5, 6 and 5 bits.
        let components = vec![
            component(0, 2, 1, 3, 5),
            component(0, 2, 0, 5, 6),
            component(0, 2, 0, 0, 5),
        ];
        assert_eq!(
            reason(&layout(flag::RGB, (0, 0), components)),
            "components of different bit depths"
        );
    }

    #[test]
    fn only_the_six_chroma_layouts_of_a_frame_are_read() {
        for (shift, subsampling) in [
            ((0, 0), ChromaSubsampling::Cs444),
            ((1, 0), ChromaSubsampling::Cs422),
            ((1, 1), ChromaSubsampling::Cs420),
            ((2, 0), ChromaSubsampling::Cs411),
            ((2, 2), ChromaSubsampling::Cs410),
            ((0, 1), ChromaSubsampling::Cs440),
        ] {
            let plan = Plan::new(&layout(0, shift, planar(8))).unwrap();
            assert!(
                matches!(plan.samples, Samples::YCbCr(_, found) if found == subsampling),
                "{shift:?}"
            );
        }
        for shift in [(3, 0), (0, 2), (2, 1)] {
            assert_eq!(
                reason(&layout(0, shift, planar(8))),
                "a chroma layout outside the six supported layouts",
                "{shift:?}"
            );
        }
    }

    #[test]
    fn formats_that_are_not_plain_integer_samples_are_refused() {
        let cases = [
            (
                flag::HARDWARE,
                "pictures in the memory of a graphics device",
            ),
            (flag::BITSTREAM, "samples that are not whole bytes"),
            (flag::BAYER, "one colour per pixel in a Bayer mosaic"),
            (flag::FLOAT, "floating-point samples"),
            (flag::XYZ, "CIE XYZ components"),
        ];
        for (flags, expected) in cases {
            assert_eq!(
                reason(&layout(flags | flag::RGB, (0, 0), planar(8))),
                expected
            );
        }
    }

    #[test]
    fn two_colour_components_are_refused() {
        assert_eq!(
            reason(&layout(0, (0, 0), planar(8)[..2].to_vec())),
            "a number of components other than one and three"
        );
    }

    #[test]
    fn grey_rgb_palette_and_alpha_formats_are_told_apart() {
        let grey = Plan::new(&layout(0, (0, 0), vec![component(0, 1, 0, 0, 8)])).unwrap();
        assert_eq!(grey.components(), Components::Grey);
        assert!(!grey.has_alpha());

        let grey_alpha = Plan::new(&layout(
            flag::ALPHA,
            (0, 0),
            vec![component(0, 2, 0, 0, 8), component(0, 2, 1, 0, 8)],
        ))
        .unwrap();
        assert_eq!(grey_alpha.components(), Components::Grey);
        assert!(grey_alpha.has_alpha());

        let rgb = Plan::new(&layout(flag::RGB, (0, 0), planar(8))).unwrap();
        assert_eq!(rgb.components(), Components::Rgb);

        let palette = Plan::new(&layout(
            flag::PALETTE | flag::ALPHA,
            (0, 0),
            vec![component(0, 1, 0, 0, 8)],
        ))
        .unwrap();
        assert_eq!(palette.components(), Components::Rgb);
        assert!(palette.has_alpha());
    }

    #[test]
    fn a_reader_takes_the_bits_of_its_sample_out_of_the_word() {
        // The R' of x2rgb10le: bits 20 to 29 of a 32-bit little-endian word.
        let red = Reader::new(component(0, 4, 2, 4, 10), false);
        let word = ((0x2A5_u32 << 20) | (0x3FF << 10) | 0x155).to_le_bytes();
        assert_eq!(red.sample(&word, 0), 0x2A5);
        assert_eq!(red.bytes_for(1), 4);

        // The luma of p010: the 10 bits sit above 6 unused ones.
        let luma = Reader::new(component(0, 2, 0, 6, 10), false);
        let mut samples = Vec::new();
        luma.append(&[0xC0, 0xFF, 0x40, 0x00], 2, &mut samples);
        assert_eq!(samples, [1023, 1]);

        let big_endian = Reader::new(component(0, 2, 0, 0, 10), true);
        assert_eq!(big_endian.sample(&[0x03, 0xFF], 0), 1023);

        // The Cr of nv12: every second byte, starting at the second.
        let chroma = Reader::new(component(1, 2, 1, 0, 8), false);
        let mut samples = Vec::new();
        chroma.append(&[1, 2, 3, 4, 5, 6], 3, &mut samples);
        assert_eq!(samples, [2, 4, 6]);
        assert_eq!(chroma.bytes_for(3), 6);
        assert_eq!(chroma.bytes_for(0), 0);
    }

    #[test]
    fn a_sample_over_a_backdrop_is_mixed_by_its_opacity_and_rounded() {
        // Opaque keeps the sample and transparent gives the backdrop.
        assert_eq!(composite(40, 255, 255, 255), 40);
        assert_eq!(composite(40, 0, 255, 255), 255);
        // (100 * 128 + 255 * 127 + 127) / 255 = 45,312 / 255 = 177.7, so 177.
        assert_eq!(composite(100, 128, 255, 255), 177);
        // (0 * 1 + 255 * 254 + 127) / 255 = 64,897 / 255 = 254.498, so 254.
        assert_eq!(composite(0, 1, 255, 255), 254);
        // 16-bit samples at their highest values do not overflow.
        assert_eq!(composite(65_535, 65_535, 65_535, 65_535), 65_535);
        assert_eq!(composite(65_535, 32_768, 0, 65_535), 32_768);
    }

    #[test]
    fn the_opacity_of_a_chroma_sample_is_the_rounded_mean_of_its_pixels() {
        // A picture of 3 by 2 pixels.
        let alpha = [0, 255, 255, 255, 255, 0];
        // Four pixels: (0 + 255 + 255 + 255) / 4 = 191.25.
        assert_eq!(mean_opacity(&alpha, 3, 0..2, 0..2), 191);
        // The last column has only two: (255 + 0) / 2 = 127.5, which rounds up.
        assert_eq!(mean_opacity(&alpha, 3, 2..3, 0..2), 128);
    }

    #[test]
    fn backdrop_levels_follow_the_range_and_the_depth() {
        let depth = |bits| BitDepth::new(bits).unwrap();
        let levels = |backdrop, range, bits| BackdropLevels::new(backdrop, range, depth(bits));
        assert_eq!(
            levels(Backdrop::White, Range::Full, 8),
            BackdropLevels {
                level: 255,
                neutral: 128
            }
        );
        assert_eq!(
            levels(Backdrop::Black, Range::Full, 8),
            BackdropLevels {
                level: 0,
                neutral: 128
            }
        );
        assert_eq!(
            levels(Backdrop::White, Range::Narrow, 8),
            BackdropLevels {
                level: 235,
                neutral: 128
            }
        );
        assert_eq!(
            levels(Backdrop::Black, Range::Narrow, 10),
            BackdropLevels {
                level: 64,
                neutral: 512
            }
        );
        assert_eq!(
            levels(Backdrop::White, Range::Narrow, 10),
            BackdropLevels {
                level: 940,
                neutral: 512
            }
        );
        assert_eq!(
            levels(Backdrop::White, Range::Full, 16),
            BackdropLevels {
                level: 65_535,
                neutral: 32_768
            }
        );
    }
}
