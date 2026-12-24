//! The size and the shape of the pictures of a video, and the frames that hold pictures of several. Why:
//! `docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md` and
//! `docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md`.

use std::fmt;
use std::sync::Arc;

use seizurecheck_core::frame::{ChromaSubsampling, Frame, FrameFormat, Pixels, StripeLines};

use crate::picture::{Backdrop, BackdropLevels};

/// The size of a picture in square pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureSize {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
}

impl PictureSize {
    /// Whether pictures of both sizes have the same shape: their widths over their heights differ by
    /// at most 1 in 100. Encoders round a side to a multiple of 2 or more, so 848 by 480 pixels go
    /// with 1920 by 1080. Why:
    /// `docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md`.
    pub(crate) fn has_the_shape_of(self, other: Self) -> bool {
        let one = u64::from(self.width) * u64::from(other.height);
        let two = u64::from(other.width) * u64::from(self.height);
        one.abs_diff(two) <= one.max(two) / 100
    }

    /// Whether a picture of the size `other` is no wider and no higher.
    pub(crate) fn holds(self, other: Self) -> bool {
        self.width >= other.width && self.height >= other.height
    }

    /// The smallest size that holds pictures of both sizes.
    pub(crate) fn with(self, other: Self) -> Self {
        Self {
            width: self.width.max(other.width),
            height: self.height.max(other.height),
        }
    }

    /// Whether a picture of this size is wider for its height than one of the size `other`.
    fn is_wider_than(self, other: Self) -> bool {
        u64::from(self.width) * u64::from(other.height)
            > u64::from(other.width) * u64::from(self.height)
    }

    /// The largest size with the shape of this one inside `frame`, rounded to whole pixels.
    pub(crate) fn fitted_into(self, frame: Self) -> Self {
        let scaled = |side: u32, to: u32, from: u32| {
            let (to, from) = (u64::from(to), u64::from(from));
            let rounded = (2 * u64::from(side) * to + from) / (2 * from);
            u32::try_from(rounded.max(1)).expect("a side inside the frame")
        };
        if frame.is_wider_than(self) {
            Self {
                width: scaled(self.width, frame.height, self.height),
                height: frame.height,
            }
        } else {
            Self {
                width: frame.width,
                height: scaled(self.height, frame.width, self.width),
            }
        }
    }
}

/// The sizes of the pictures of a file, in square pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureSizes {
    /// The smallest size that holds every picture.
    pub largest: PictureSize,
    /// The size of the picture that is widest for its height.
    widest: PictureSize,
    /// The size of the picture that is highest for its width.
    highest: PictureSize,
}

impl PictureSizes {
    /// Those of a file whose pictures all have the size `size`.
    #[must_use]
    pub fn of(size: PictureSize) -> Self {
        Self {
            largest: size,
            widest: size,
            highest: size,
        }
    }

    /// Takes the size of one more picture.
    pub fn add(&mut self, size: PictureSize) {
        self.largest = self.largest.with(size);
        if size.is_wider_than(self.widest) {
            self.widest = size;
        }
        if self.highest.is_wider_than(size) {
            self.highest = size;
        }
    }

    /// Whether every picture has the shape of [`Self::largest`], up to 1 part in 100.
    #[must_use]
    pub fn have_one_shape(self) -> bool {
        self.widest.has_the_shape_of(self.largest) && self.highest.has_the_shape_of(self.largest)
    }

    /// The smallest size with the shape of a screen, `width` by `height` in any unit above 0, that
    /// holds every picture, so that none is shrunk. The side that follows from the other one is rounded
    /// down. Rounded up, it would make the windows of WCAG and Trace a little larger than for the
    /// picture alone. A side longer than `u32::MAX` pixels becomes that long.
    #[must_use]
    pub fn on_a_screen(self, (width, height): (u64, u64)) -> PictureSize {
        let along = |side: u32, to: u64, from: u64| {
            let side = u128::from(side) * u128::from(to) / u128::from(from);
            u32::try_from(side).unwrap_or(u32::MAX)
        };
        let PictureSize {
            width: across,
            height: down,
        } = self.largest;
        if u128::from(across) * u128::from(height) >= u128::from(down) * u128::from(width) {
            PictureSize {
                width: across,
                height: along(across, height, width),
            }
        } else {
            PictureSize {
                width: along(down, width, height),
                height: down,
            }
        }
    }
}

impl fmt::Display for PictureSize {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} by {}", self.width, self.height)
    }
}

/// `frame`, a picture with a chroma sample for every pixel, in the middle of a frame of `format`, which
/// is as large or larger, with black around it.
pub(crate) fn in_black(frame: &Frame, format: FrameFormat) -> Frame {
    let sides = |format: &FrameFormat| {
        let side = |side| usize::try_from(side).expect("a side of a frame fits in usize");
        (side(format.width), side(format.height))
    };
    let (inner, outer) = (sides(frame.format()), sides(&format));
    let black = BackdropLevels::new(Backdrop::Black, format.colour.range, format.bit_depth);
    let (level, neutral) = (black.level(), black.neutral());
    let narrow = |value: u16| u8::try_from(value).expect("an 8-bit frame has 8-bit levels");
    let pixels = match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            Pixels::PackedRgb(plane_in_black(samples, 3, level, inner, outer))
        }
        Pixels::PlanarYCbCr { y, cb, cr, .. } => Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: plane_in_black(y, 1, level, inner, outer),
            cb: plane_in_black(cb, 1, neutral, inner, outer),
            cr: plane_in_black(cr, 1, neutral, inner, outer),
        },
        Pixels::PlanarYCbCr8 { y, cb, cr, .. } => Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs444,
            y: plane_in_black(y, 1, narrow(level), inner, outer),
            cb: plane_in_black(cb, 1, narrow(neutral), inner, outer),
            cr: plane_in_black(cr, 1, narrow(neutral), inner, outer),
        },
    };
    let framed = Frame::new(format, frame.timestamp(), pixels)
        .expect("the samples of a valid frame with black around them make a valid frame");
    let Some(lines) = frame.stripe_lines() else {
        return framed;
    };
    let columns = lines_in_black(lines.columns(), outer.0);
    let rows = lines_in_black(lines.rows(), outer.1);
    framed
        .with_stripe_lines(Arc::new(StripeLines::new(columns, rows)))
        .expect("the lines of a picture lie inside the frame around it")
}

/// The lines of a picture for the pattern check, once the picture is in the middle of a frame of `outer`
/// lines.
fn lines_in_black(lines: &[usize], outer: usize) -> Vec<usize> {
    let before = (outer - lines.len()) / 2;
    let mut framed: Vec<usize> = (0..outer).collect();
    for (at, line) in framed[before..].iter_mut().zip(lines) {
        *at = before + line;
    }
    framed
}

/// A plane of `inner` = (width, height) pixels, `components` samples each, in the middle of one of
/// `outer` pixels, whose other samples are `black`.
fn plane_in_black<T: Copy>(
    samples: &[T],
    components: usize,
    black: T,
    inner: (usize, usize),
    outer: (usize, usize),
) -> Vec<T> {
    let (left, above) = ((outer.0 - inner.0) / 2, (outer.1 - inner.1) / 2);
    let mut plane = vec![black; outer.0 * outer.1 * components];
    let rows = plane.chunks_exact_mut(outer.0 * components).skip(above);
    for (row, stored) in rows.zip(samples.chunks_exact(inner.0 * components)) {
        row[left * components..][..stored.len()].copy_from_slice(stored);
    }
    plane
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, StripeLines, TimeBase,
        Timestamp,
    };

    use super::{PictureSize, PictureSizes, in_black};

    fn size((width, height): (u32, u32)) -> PictureSize {
        PictureSize { width, height }
    }

    #[test]
    fn sizes_have_one_shape_up_to_the_rounding_of_a_side() {
        let same = |one: (u32, u32), two: (u32, u32)| {
            let (one, two) = (size(one), size(two));
            assert_eq!(one.has_the_shape_of(two), two.has_the_shape_of(one));
            one.has_the_shape_of(two)
        };
        for size in [
            (1280, 720),
            (854, 480),
            (848, 480),
            (426, 240),
            (1920, 1088),
        ] {
            assert!(same((1920, 1080), size), "{size:?}");
        }
        // Another shape of television, a resized window, a turned phone and a film without its bars.
        for size in [(1440, 1080), (1152, 720), (1080, 1920), (1920, 1040)] {
            assert!(!same((1920, 1080), size), "{size:?}");
        }
        // Exactly 1 in 100 apart, and just more.
        assert!(same((10_000, 10_000), (9_900, 10_000)));
        assert!(!same((10_000, 10_000), (9_899, 10_000)));
        // The longest sides there are.
        assert!(same((u32::MAX, u32::MAX), (u32::MAX, u32::MAX)));
        assert!(!same((u32::MAX, 1), (1, u32::MAX)));
    }

    fn sizes(all: &[(u32, u32)]) -> PictureSizes {
        let mut sizes = PictureSizes::of(size(all[0]));
        for &other in &all[1..] {
            sizes.add(size(other));
        }
        sizes
    }

    #[test]
    fn the_sizes_have_one_shape_when_every_picture_has_that_of_the_largest() {
        assert!(sizes(&[(848, 480), (1920, 1080), (1280, 720)]).have_one_shape());
        // Neither picture holds the other.
        let both = sizes(&[(1920, 1072), (1912, 1080)]);
        assert_eq!(both.largest, size((1920, 1080)));
        assert!(both.have_one_shape());
        // Each step is below 1 in 100, and both together are not.
        assert!(!sizes(&[(200, 100), (202, 100), (204, 100)]).have_one_shape());
        assert!(!sizes(&[(204, 100), (202, 100), (200, 100)]).have_one_shape());
        assert!(!sizes(&[(720, 1280), (1280, 720)]).have_one_shape());
        // A picture in the middle can have another shape than both ends.
        assert!(!sizes(&[(1280, 720), (720, 1280), (1280, 720)]).have_one_shape());
    }

    #[test]
    fn a_frame_of_the_shape_of_the_screen_holds_every_picture() {
        let on = |all: &[(u32, u32)], screen| {
            let PictureSize { width, height } = sizes(all).on_a_screen(screen);
            (width, height)
        };
        assert_eq!(on(&[(1280, 720), (1152, 720)], (1920, 1080)), (1280, 720));
        assert_eq!(on(&[(1280, 720), (720, 1280)], (1920, 1080)), (2275, 1280));
        assert_eq!(on(&[(1280, 720), (720, 1280)], (1080, 1920)), (1280, 2275));
        assert_eq!(on(&[(1280, 720), (1280, 960)], (400, 300)), (1280, 960));
        assert_eq!(on(&[(1000, 10), (999, 1)], (1920, 1080)), (1000, 562));
        // A web page can draw a video on a line.
        assert_eq!(on(&[(1280, 720)], (1, u64::MAX)), (1280, u32::MAX));
    }

    #[test]
    fn a_picture_is_fitted_into_a_frame_with_its_shape() {
        let fitted = |picture, frame| {
            let PictureSize { width, height } = size(picture).fitted_into(size(frame));
            (width, height)
        };
        assert_eq!(fitted((1280, 720), (1920, 1080)), (1920, 1080));
        assert_eq!(fitted((720, 1280), (2275, 1280)), (720, 1280));
        assert_eq!(fitted((1280, 720), (2275, 1280)), (2275, 1280));
        assert_eq!(fitted((640, 480), (1920, 1080)), (1440, 1080));
        assert_eq!(fitted((1000, 10), (1920, 1080)), (1920, 19));
        assert_eq!(fitted((3, 2), (100, 100)), (100, 67));
        assert_eq!(fitted((4, 3), (90, 100)), (90, 68));
        assert_eq!(fitted((10_000, 1), (1920, 1080)), (1920, 1));
    }

    fn frame(width: u32, height: u32, bits: u8, pixels: Pixels) -> Frame {
        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(bits).expect("a depth"),
            field_order: FieldOrder::Progressive,
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: match pixels {
                    Pixels::PackedRgb(_) => Matrix::Identity,
                    _ => Matrix::Bt709,
                },
                range: Range::Narrow,
            },
        };
        let time_base = TimeBase::new(1, 25).expect("a time base");
        Frame::new(format, Timestamp { pts: 7, time_base }, pixels).expect("a frame")
    }

    #[test]
    fn a_picture_stands_in_the_middle_of_black() {
        let subsampling = ChromaSubsampling::Cs444;
        let small = frame(
            1,
            2,
            8,
            Pixels::PlanarYCbCr8 {
                subsampling,
                y: vec![100, 101],
                cb: vec![50, 51],
                cr: vec![60, 61],
            },
        );
        let wide = FrameFormat {
            width: 4,
            ..*small.format()
        };
        let framed = in_black(&small, wide);
        assert_eq!(framed.timestamp(), small.timestamp());
        assert_eq!(framed.format(), &wide);
        assert_eq!(
            framed.pixels(),
            &Pixels::PlanarYCbCr8 {
                subsampling,
                y: vec![16, 100, 16, 16, 16, 101, 16, 16],
                cb: vec![128, 50, 128, 128, 128, 51, 128, 128],
                cr: vec![128, 60, 128, 128, 128, 61, 128, 128],
            }
        );

        let deep = frame(
            1,
            1,
            10,
            Pixels::PlanarYCbCr {
                subsampling,
                y: vec![500],
                cb: vec![300],
                cr: vec![400],
            },
        );
        let high = FrameFormat {
            height: 3,
            ..*deep.format()
        };
        assert_eq!(
            in_black(&deep, high).pixels(),
            &Pixels::PlanarYCbCr {
                subsampling,
                y: vec![64, 500, 64],
                cb: vec![512, 300, 512],
                cr: vec![512, 400, 512],
            }
        );

        let rgb = frame(1, 1, 8, Pixels::PackedRgb(vec![200, 201, 202]));
        let wide = FrameFormat {
            width: 2,
            ..*rgb.format()
        };
        assert_eq!(
            in_black(&rgb, wide).pixels(),
            &Pixels::PackedRgb(vec![200, 201, 202, 16, 16, 16])
        );
    }

    #[test]
    fn a_picture_in_black_keeps_the_lines_for_the_pattern_check() {
        let stored = frame(3, 2, 8, Pixels::PackedRgb(vec![200; 18]));
        let lines = Arc::new(StripeLines::new(vec![0, 2, 2], vec![1, 1]));
        let stretched = stored
            .clone()
            .with_stripe_lines(lines)
            .expect("lines that fit");
        let around = FrameFormat {
            width: 6,
            height: 5,
            ..*stored.format()
        };
        let expected = StripeLines::new(vec![0, 1, 3, 3, 4, 5], vec![0, 2, 2, 3, 4]);
        assert_eq!(
            in_black(&stretched, around).stripe_lines().map(Arc::as_ref),
            Some(&expected)
        );
        assert_eq!(in_black(&stored, around).stripe_lines(), None);
    }
}
