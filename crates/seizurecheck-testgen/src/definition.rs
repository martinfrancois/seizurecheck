//! A synthetic test video as data: size, bit depth, colour encoding, frame rate, background and
//! layers. Nothing here is fixed to Trace's 1920 x 1080, 8-bit, 30 frames per second media, so
//! definitions at other sizes, depths and rates use the same model.

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::render::Frames;

/// A positive rational number, used for frame rates and time bases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rational {
    /// The numerator.
    pub numerator: u32,
    /// The denominator.
    pub denominator: u32,
}

impl Rational {
    /// The reciprocal: the time base of a frame rate, or the frame rate of a time base.
    #[must_use]
    pub fn reciprocal(self) -> Self {
        Self {
            numerator: self.denominator,
            denominator: self.numerator,
        }
    }
}

/// How a definition's code values are to be read.
///
/// The colour encoding travels with every frame, so SDR and HDR content share one frame type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColourEncoding {
    /// sRGB primaries and transfer function, full range R'G'B', as IEC 61966-2-1 defines it.
    Srgb,
    /// SDR video as R'G'B': BT.709 primaries and transfer function, narrow range, with black at
    /// code value 16 and white at 235 of an 8-bit signal, scaled to the bit depth.
    Bt709Video,
    /// PQ content as R'G'B': BT.2020 primaries and the PQ transfer function of ITU-R BT.2100,
    /// narrow range, with black at code value 64 and nominal peak at 940 of a 10-bit signal,
    /// scaled to the bit depth.
    Bt2100Pq,
    /// HLG content as R'G'B': BT.2020 primaries and the HLG transfer function of ITU-R BT.2100,
    /// narrow range, with the same code values as [`Self::Bt2100Pq`].
    Bt2100Hlg,
}

/// Which pixels a layer covers, row by row from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    width: u32,
    height: u32,
    covered: Arc<[bool]>,
}

impl Mask {
    /// A mask of `width` x `height` pixels, with one value per pixel, row by row.
    ///
    /// # Errors
    ///
    /// [`DefinitionError::MaskLength`] when `covered` does not hold exactly one value per pixel.
    pub fn new(width: u32, height: u32, covered: Vec<bool>) -> Result<Self, DefinitionError> {
        let expected = pixel_count(width, height);
        if covered.len() != expected {
            return Err(DefinitionError::MaskLength {
                expected,
                actual: covered.len(),
            });
        }
        Ok(Self {
            width,
            height,
            covered: Arc::from(covered),
        })
    }

    /// The width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// One value per pixel, row by row: `true` where the layer is drawn.
    #[must_use]
    pub fn covered(&self) -> &[bool] {
        &self.covered
    }
}

/// One layer: a mask and the colour it shows in each frame of the sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// The pixels the layer covers.
    pub mask: Mask,
    /// The R'G'B' code values per frame, at the definition's bit depth. `None` leaves the layer
    /// undrawn in that frame. After the last entry the layer is not drawn at all.
    pub colours: Vec<Option<[u16; 3]>>,
}

/// A synthetic test video, rendered with [`VideoDefinition::frames`].
///
/// Every frame starts as the background. The layers are drawn over it in list order, so a later
/// layer covers an earlier one where both are drawn. The video has `lead_in` copies of its first
/// frame, then one frame per entry of the longest layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoDefinition {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Bits per sample, from [`MIN_BIT_DEPTH`] to [`MAX_BIT_DEPTH`].
    pub bit_depth: u8,
    /// How the code values are to be read.
    pub colour_encoding: ColourEncoding,
    /// Frames per second.
    pub frame_rate: Rational,
    /// How many copies of the first frame come before the sequence.
    pub lead_in: u32,
    /// The R'G'B' code values of every pixel no drawn layer covers.
    pub background: [u16; 3],
    /// The layers, bottom first.
    pub layers: Vec<Layer>,
}

/// The smallest bit depth: video is not coded with fewer bits per sample.
pub const MIN_BIT_DEPTH: u8 = 8;

/// The largest bit depth a frame can hold: samples are at most 16 bits wide.
pub const MAX_BIT_DEPTH: u8 = 16;

impl VideoDefinition {
    /// The frames, rendered one at a time as the iterator advances.
    ///
    /// # Errors
    ///
    /// A [`DefinitionError`] when the definition can't be rendered: a bit depth outside the range
    /// from [`MIN_BIT_DEPTH`] to [`MAX_BIT_DEPTH`], a zero in the frame rate, no frame at all,
    /// more layers than [`MAX_LAYERS`], a mask of another size than the video, or a code value
    /// above the bit depth.
    pub fn frames(&self) -> Result<Frames<'_>, DefinitionError> {
        self.validate()?;
        Ok(Frames::new(self))
    }

    /// The number of frames: the lead-in plus the longest layer, or 0 when no layer has a
    /// frame.
    ///
    /// # Panics
    ///
    /// Only on a target whose `usize` is narrower than 32 bits.
    #[must_use]
    pub fn frame_count(&self) -> usize {
        let sequence = self
            .layers
            .iter()
            .map(|layer| layer.colours.len())
            .max()
            .unwrap_or(0);
        if sequence == 0 {
            return 0;
        }
        usize::try_from(self.lead_in).expect("a u32 fits in usize") + sequence
    }

    fn validate(&self) -> Result<(), DefinitionError> {
        if !(MIN_BIT_DEPTH..=MAX_BIT_DEPTH).contains(&self.bit_depth) {
            return Err(DefinitionError::BitDepth(self.bit_depth));
        }
        if self.frame_rate.numerator == 0 || self.frame_rate.denominator == 0 {
            return Err(DefinitionError::FrameRate);
        }
        if self.frame_count() == 0 {
            return Err(DefinitionError::NoFrames);
        }
        if self.layers.len() > MAX_LAYERS {
            return Err(DefinitionError::TooManyLayers(self.layers.len()));
        }
        let largest = (1_u32 << self.bit_depth) - 1;
        let colours = self
            .layers
            .iter()
            .flat_map(|layer| layer.colours.iter().flatten())
            .chain([&self.background]);
        for colour in colours {
            if let Some(&value) = colour.iter().find(|&&value| u32::from(value) > largest) {
                return Err(DefinitionError::ColourOutOfRange {
                    value,
                    bit_depth: self.bit_depth,
                });
            }
        }
        for (index, layer) in self.layers.iter().enumerate() {
            if (layer.mask.width, layer.mask.height) != (self.width, self.height) {
                return Err(DefinitionError::MaskSize {
                    layer: index,
                    width: layer.mask.width,
                    height: layer.mask.height,
                });
            }
        }
        Ok(())
    }
}

/// The most layers a definition can have. The renderer keeps the set of layers covering a pixel
/// as the bits of a `u64`.
pub const MAX_LAYERS: usize = 64;

/// Why a definition can't be rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionError {
    /// The bit depth is outside the range from [`MIN_BIT_DEPTH`] to [`MAX_BIT_DEPTH`].
    BitDepth(u8),
    /// The frame rate has a zero numerator or denominator.
    FrameRate,
    /// No layer has a single frame.
    NoFrames,
    /// More layers than [`MAX_LAYERS`].
    TooManyLayers(usize),
    /// A layer's mask is not the size of the video.
    MaskSize {
        /// The layer's position in the list, from 0.
        layer: usize,
        /// The mask's width.
        width: u32,
        /// The mask's height.
        height: u32,
    },
    /// A mask does not hold one value per pixel.
    MaskLength {
        /// Width times height.
        expected: usize,
        /// The number of values given.
        actual: usize,
    },
    /// A code value does not fit the bit depth.
    ColourOutOfRange {
        /// The code value.
        value: u16,
        /// The definition's bit depth.
        bit_depth: u8,
    },
}

impl fmt::Display for DefinitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BitDepth(depth) => write!(
                formatter,
                "bit depth {depth} is not between {MIN_BIT_DEPTH} and {MAX_BIT_DEPTH}"
            ),
            Self::FrameRate => write!(formatter, "the frame rate has a zero in it"),
            Self::NoFrames => write!(formatter, "no layer has a frame"),
            Self::TooManyLayers(count) => {
                write!(formatter, "{count} layers, more than {MAX_LAYERS}")
            }
            Self::MaskSize {
                layer,
                width,
                height,
            } => write!(
                formatter,
                "the mask of layer {layer} is {width} x {height}, not the size of the video"
            ),
            Self::MaskLength { expected, actual } => write!(
                formatter,
                "a mask of {expected} pixels was given {actual} values"
            ),
            Self::ColourOutOfRange { value, bit_depth } => {
                write!(
                    formatter,
                    "code value {value} does not fit {bit_depth} bits"
                )
            }
        }
    }
}

impl Error for DefinitionError {}

/// Width times height.
pub(crate) fn pixel_count(width: u32, height: u32) -> usize {
    usize::try_from(u64::from(width) * u64::from(height)).expect("a frame fits in memory")
}
