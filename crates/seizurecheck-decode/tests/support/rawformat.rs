//! How FFmpeg's raw pixel formats lay out their samples, written down by hand.
//!
//! The decoder reads frames through FFmpeg's own description of each pixel format. This table
//! is a second, independent statement of the same layouts. `examples/fixture_sources.rs` writes
//! the raw fixture sources from it, and the tests build from it the frame each fixture must
//! decode to, so a wrong plane, byte order, shift or chroma size in the decoder shows up as a
//! sample that differs.

use seizurecheck_core::frame::{ChromaSubsampling, Pixels};

use super::pattern;

/// What the three numbers of a pixel mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// R', G' and B'.
    Rgb,
    /// Y', Cb and Cr.
    YCbCr,
    /// Y' alone. The second and third number of a pixel are not stored.
    Grey,
}

/// How one sample is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// One byte.
    Byte,
    /// Two bytes, low byte first.
    LittleEndian,
    /// Two bytes, high byte first.
    BigEndian,
}

/// What one position of a pixel or one plane holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The first, second or third number of the pixel.
    Component(usize),
    /// Opacity: the highest code value is opaque.
    Alpha,
    /// A sample no reader may use.
    Padding,
}

use Slot::{Alpha, Component, Padding};

/// Where the samples of a frame go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// One plane per slot, in this order.
    Planar(&'static [Slot]),
    /// One plane, the slots of a pixel side by side.
    Packed(&'static [Slot]),
    /// A luma plane, then one plane of chroma pairs.
    SemiPlanar {
        /// Whether Cb comes before Cr in a pair.
        cb_first: bool,
    },
    /// One plane of 4:2:2: two pixels share four samples, in this order. `Component(0)` appears
    /// twice, first for the left pixel.
    PackedPair([Slot; 4]),
    /// One byte per pixel that selects a colour, then 256 colours of four bytes: B', G', R' and
    /// alpha.
    Palette,
}

/// One raw pixel format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawFormat {
    /// FFmpeg's name for the format.
    pub name: &'static str,
    /// What the three numbers of a pixel mean.
    pub family: Family,
    /// The bits per sample.
    pub bit_depth: u8,
    /// How a sample is stored.
    pub word: Word,
    /// How often the width and the height halve to give the chroma size.
    pub chroma_shift: (u32, u32),
    /// Where the samples go.
    pub layout: Layout,
}

impl RawFormat {
    /// Whether the format stores opacity.
    pub fn has_alpha(&self) -> bool {
        match self.layout {
            Layout::Planar(slots) | Layout::Packed(slots) => slots.contains(&Alpha),
            Layout::Palette => true,
            Layout::SemiPlanar { .. } | Layout::PackedPair(_) => false,
        }
    }

    fn highest(&self) -> u16 {
        u16::MAX >> (16 - self.bit_depth)
    }

    fn chroma_size(&self, width: u32, height: u32) -> (u32, u32) {
        (
            width.div_ceil(1 << self.chroma_shift.0),
            height.div_ceil(1 << self.chroma_shift.1),
        )
    }
}

const fn planar(
    name: &'static str,
    family: Family,
    bit_depth: u8,
    word: Word,
    chroma_shift: (u32, u32),
    slots: &'static [Slot],
) -> RawFormat {
    RawFormat {
        name,
        family,
        bit_depth,
        word,
        chroma_shift,
        layout: Layout::Planar(slots),
    }
}

const fn packed(
    name: &'static str,
    family: Family,
    bit_depth: u8,
    word: Word,
    slots: &'static [Slot],
) -> RawFormat {
    RawFormat {
        name,
        family,
        bit_depth,
        word,
        chroma_shift: (0, 0),
        layout: Layout::Packed(slots),
    }
}

const fn semi_planar(
    name: &'static str,
    bit_depth: u8,
    word: Word,
    chroma_shift: (u32, u32),
    cb_first: bool,
) -> RawFormat {
    RawFormat {
        name,
        family: Family::YCbCr,
        bit_depth,
        word,
        chroma_shift,
        layout: Layout::SemiPlanar { cb_first },
    }
}

const YCBCR: &[Slot] = &[Component(0), Component(1), Component(2)];
const YCBCR_ALPHA: &[Slot] = &[Component(0), Component(1), Component(2), Alpha];
/// FFmpeg's planar R'G'B' formats store green first.
const GBR: &[Slot] = &[Component(1), Component(2), Component(0)];
const GBR_ALPHA: &[Slot] = &[Component(1), Component(2), Component(0), Alpha];
const RGB: &[Slot] = &[Component(0), Component(1), Component(2)];
const BGR: &[Slot] = &[Component(2), Component(1), Component(0)];

const C420: (u32, u32) = (1, 1);
const C422: (u32, u32) = (1, 0);
const C444: (u32, u32) = (0, 0);

use Family::{Grey, Rgb, YCbCr};
use Word::{BigEndian, Byte, LittleEndian};

/// Every raw pixel format that has a fixture.
pub const FORMATS: &[RawFormat] = &[
    planar("yuv420p", YCbCr, 8, Byte, C420, YCBCR),
    planar("yuv422p", YCbCr, 8, Byte, C422, YCBCR),
    planar("yuv444p", YCbCr, 8, Byte, C444, YCBCR),
    planar("yuv420p10le", YCbCr, 10, LittleEndian, C420, YCBCR),
    planar("yuv422p10le", YCbCr, 10, LittleEndian, C422, YCBCR),
    planar("yuv444p10le", YCbCr, 10, LittleEndian, C444, YCBCR),
    planar("yuv420p12le", YCbCr, 12, LittleEndian, C420, YCBCR),
    planar("yuv422p12le", YCbCr, 12, LittleEndian, C422, YCBCR),
    planar("yuv444p12le", YCbCr, 12, LittleEndian, C444, YCBCR),
    planar("yuv420p16le", YCbCr, 16, LittleEndian, C420, YCBCR),
    planar("yuv422p16le", YCbCr, 16, LittleEndian, C422, YCBCR),
    planar("yuv444p16le", YCbCr, 16, LittleEndian, C444, YCBCR),
    planar("yuv420p10be", YCbCr, 10, BigEndian, C420, YCBCR),
    planar("yuva420p", YCbCr, 8, Byte, C420, YCBCR_ALPHA),
    planar("yuva444p10le", YCbCr, 10, LittleEndian, C444, YCBCR_ALPHA),
    semi_planar("nv12", 8, Byte, C420, true),
    semi_planar("nv21", 8, Byte, C420, false),
    RawFormat {
        name: "yuyv422",
        family: YCbCr,
        bit_depth: 8,
        word: Byte,
        chroma_shift: C422,
        layout: Layout::PackedPair([Component(0), Component(1), Component(0), Component(2)]),
    },
    RawFormat {
        name: "uyvy422",
        family: YCbCr,
        bit_depth: 8,
        word: Byte,
        chroma_shift: C422,
        layout: Layout::PackedPair([Component(1), Component(0), Component(2), Component(0)]),
    },
    planar("gray", Grey, 8, Byte, C444, &[Component(0)]),
    planar("gray10le", Grey, 10, LittleEndian, C444, &[Component(0)]),
    planar("gray12le", Grey, 12, LittleEndian, C444, &[Component(0)]),
    planar("gray16le", Grey, 16, LittleEndian, C444, &[Component(0)]),
    packed("ya8", Grey, 8, Byte, &[Component(0), Alpha]),
    packed("ya16be", Grey, 16, BigEndian, &[Component(0), Alpha]),
    packed(
        "vuya",
        YCbCr,
        8,
        Byte,
        &[Component(2), Component(1), Component(0), Alpha],
    ),
    packed("rgb24", Rgb, 8, Byte, RGB),
    packed("bgr24", Rgb, 8, Byte, BGR),
    packed("rgb48le", Rgb, 16, LittleEndian, RGB),
    packed("rgb48be", Rgb, 16, BigEndian, RGB),
    packed("bgr48le", Rgb, 16, LittleEndian, BGR),
    packed(
        "rgba",
        Rgb,
        8,
        Byte,
        &[Component(0), Component(1), Component(2), Alpha],
    ),
    packed(
        "bgra",
        Rgb,
        8,
        Byte,
        &[Component(2), Component(1), Component(0), Alpha],
    ),
    packed(
        "argb",
        Rgb,
        8,
        Byte,
        &[Alpha, Component(0), Component(1), Component(2)],
    ),
    packed(
        "abgr",
        Rgb,
        8,
        Byte,
        &[Alpha, Component(2), Component(1), Component(0)],
    ),
    packed(
        "rgb0",
        Rgb,
        8,
        Byte,
        &[Component(0), Component(1), Component(2), Padding],
    ),
    packed(
        "0bgr",
        Rgb,
        8,
        Byte,
        &[Padding, Component(2), Component(1), Component(0)],
    ),
    packed(
        "rgba64le",
        Rgb,
        16,
        LittleEndian,
        &[Component(0), Component(1), Component(2), Alpha],
    ),
    planar("gbrp", Rgb, 8, Byte, C444, GBR),
    planar("gbrp10le", Rgb, 10, LittleEndian, C444, GBR),
    planar("gbrp12le", Rgb, 12, LittleEndian, C444, GBR),
    planar("gbrp16le", Rgb, 16, LittleEndian, C444, GBR),
    planar("gbrap", Rgb, 8, Byte, C444, GBR_ALPHA),
    RawFormat {
        name: "pal8",
        family: Rgb,
        bit_depth: 8,
        word: Byte,
        chroma_shift: C444,
        layout: Layout::Palette,
    },
];

/// The format FFmpeg calls `name`.
///
/// # Panics
///
/// When the table has no such format.
pub fn format(name: &str) -> &'static RawFormat {
    FORMATS
        .iter()
        .find(|format| format.name == name)
        .unwrap_or_else(|| panic!("no raw format named {name}"))
}

/// One rendered frame with what a raw format needs to know about it.
pub struct Picture<'a> {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The frame's position in the video, which moves the transparent pixels.
    pub index: usize,
    /// Three numbers per pixel, row by row.
    pub samples: &'a [u16],
}

impl Picture<'_> {
    fn component(&self, x: u32, y: u32, component: usize) -> u16 {
        let pixel = usize::try_from(y * self.width + x).expect("a small frame");
        self.samples[pixel * 3 + component]
    }

    fn transparent(&self, x: u32, y: u32) -> bool {
        pattern::transparent(x, y, self.index)
    }

    fn positions(&self) -> impl Iterator<Item = (u32, u32)> + use<> {
        let (width, height) = (self.width, self.height);
        (0..height).flat_map(move |y| (0..width).map(move |x| (x, y)))
    }
}

/// The bytes of one frame in a raw format, as FFmpeg's `rawvideo` reads them.
///
/// A subsampled chroma sample is the one of the top left pixel it covers. A format with alpha
/// gets no opacity at all where [`pattern::transparent`] says so and full opacity elsewhere.
pub fn encode(format: &RawFormat, picture: &Picture) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut put = |value: u16| match format.word {
        Byte => bytes.push(u8::try_from(value).expect("an 8-bit sample")),
        LittleEndian => bytes.extend(value.to_le_bytes()),
        BigEndian => bytes.extend(value.to_be_bytes()),
    };
    let alpha = |x, y| {
        if picture.transparent(x, y) {
            0
        } else {
            format.highest()
        }
    };
    let slot = |slot: Slot, x, y| match slot {
        Component(component) => picture.component(x, y, component),
        Alpha => alpha(x, y),
        Padding => 0,
    };
    let (chroma_width, chroma_height) = format.chroma_size(picture.width, picture.height);
    let chroma_positions = || {
        (0..chroma_height).flat_map(move |y| {
            (0..chroma_width).map(move |x| (x << format.chroma_shift.0, y << format.chroma_shift.1))
        })
    };
    match format.layout {
        Layout::Planar(slots) => {
            for &plane in slots {
                let subsampled = format.family == YCbCr && matches!(plane, Component(1 | 2));
                if subsampled {
                    chroma_positions().for_each(|(x, y)| put(slot(plane, x, y)));
                } else {
                    picture
                        .positions()
                        .for_each(|(x, y)| put(slot(plane, x, y)));
                }
            }
        }
        Layout::Packed(slots) => {
            for (x, y) in picture.positions() {
                for &entry in slots {
                    put(slot(entry, x, y));
                }
            }
        }
        Layout::SemiPlanar { cb_first } => {
            picture
                .positions()
                .for_each(|(x, y)| put(picture.component(x, y, 0)));
            let pair = if cb_first { [1, 2] } else { [2, 1] };
            for (x, y) in chroma_positions() {
                for component in pair {
                    put(picture.component(x, y, component));
                }
            }
        }
        Layout::PackedPair(slots) => {
            assert_eq!(picture.width % 2, 0, "a pair needs two pixels");
            for (x, y) in picture.positions().filter(|(x, _)| x % 2 == 0) {
                let mut luma = [x, x + 1].into_iter();
                for entry in slots {
                    let column = match entry {
                        Component(0) => luma.next().expect("two luma samples per pair"),
                        _ => x,
                    };
                    put(slot(entry, column, y));
                }
            }
        }
        Layout::Palette => bytes.extend(palette_frame(picture)),
    }
    bytes
}

/// The palette entry that is fully transparent. Its colour must never reach a decoded frame.
const TRANSPARENT_ENTRY: [u8; 4] = [0x56, 0x34, 0x12, 0x00];

fn palette_frame(picture: &Picture) -> Vec<u8> {
    let mut colours: Vec<[u8; 4]> = vec![TRANSPARENT_ENTRY];
    let mut bytes = Vec::new();
    for (x, y) in picture.positions() {
        let [red, green, blue] = [0, 1, 2]
            .map(|component| u8::try_from(picture.component(x, y, component)).expect("8 bits"));
        let entry = if picture.transparent(x, y) {
            TRANSPARENT_ENTRY
        } else {
            [blue, green, red, u8::MAX]
        };
        let index = colours
            .iter()
            .position(|&colour| colour == entry)
            .unwrap_or_else(|| {
                colours.push(entry);
                colours.len() - 1
            });
        bytes.push(u8::try_from(index).expect("fewer than 256 colours"));
    }
    colours.resize(256, [0, 0, 0, u8::MAX]);
    bytes.extend(colours.into_iter().flatten());
    bytes
}

/// What stands in for a transparent pixel once the decoder has put the frame on its backdrop.
#[derive(Clone, Copy, Debug)]
pub struct Backdrop {
    /// The code value of R', G', B' or Y'.
    pub level: u16,
    /// The code value of Cb and Cr: no colour.
    pub neutral: u16,
}

/// The samples a frame in a raw format must decode to.
///
/// A grey format becomes Y'CbCr with 4:2:0 chroma planes that hold no colour.
pub fn decoded(format: &RawFormat, picture: &Picture, backdrop: Backdrop) -> Pixels {
    let hidden = |x, y| format.has_alpha() && picture.transparent(x, y);
    let level = |x, y, component| {
        if hidden(x, y) {
            backdrop.level
        } else {
            picture.component(x, y, component)
        }
    };
    if format.family == Rgb {
        return Pixels::PackedRgb(
            picture
                .positions()
                .flat_map(|(x, y)| [0, 1, 2].map(|component| level(x, y, component)))
                .collect(),
        );
    }
    let y = picture.positions().map(|(x, y)| level(x, y, 0)).collect();
    if format.family == Grey {
        let chroma = usize::try_from(picture.width.div_ceil(2) * picture.height.div_ceil(2))
            .expect("a small frame");
        return Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y,
            cb: vec![backdrop.neutral; chroma],
            cr: vec![backdrop.neutral; chroma],
        };
    }
    let (chroma_width, chroma_height) = format.chroma_size(picture.width, picture.height);
    let chroma = |component| {
        (0..chroma_height)
            .flat_map(|y| {
                (0..chroma_width)
                    .map(move |x| (x << format.chroma_shift.0, y << format.chroma_shift.1))
            })
            .map(|(x, y)| {
                if hidden(x, y) {
                    backdrop.neutral
                } else {
                    picture.component(x, y, component)
                }
            })
            .collect()
    };
    Pixels::PlanarYCbCr {
        subsampling: match format.chroma_shift {
            C444 => ChromaSubsampling::Cs444,
            C422 => ChromaSubsampling::Cs422,
            _ => ChromaSubsampling::Cs420,
        },
        y,
        cb: chroma(1),
        cr: chroma(2),
    }
}
