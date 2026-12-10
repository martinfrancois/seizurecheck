//! A rendered frame.

use std::sync::Arc;

use crate::definition::{ColourEncoding, Rational};

/// One rendered frame: packed R'G'B' code values with an exact timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Bits per sample.
    pub bit_depth: u8,
    /// How the code values are to be read.
    pub colour_encoding: ColourEncoding,
    /// The presentation time in units of `time_base`. Frame `n` of a video has timestamp `n`.
    pub timestamp: i64,
    /// Seconds per timestamp unit: the reciprocal of the frame rate.
    pub time_base: Rational,
    /// The code values, R, G and B per pixel, row by row from the top left, with no padding.
    pub samples: Samples,
}

/// The code values of a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Samples {
    /// One byte per sample, for a bit depth of 8.
    Eight(Vec<u8>),
    /// One `u16` per sample, for bit depths from 9 to 16. The value sits in the low bits.
    Sixteen(Vec<u16>),
}

/// One rendered frame whose sample buffer is shared across frames that repeat the same picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFrame {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Bits per sample.
    pub bit_depth: u8,
    /// How the code values are to be read.
    pub colour_encoding: ColourEncoding,
    /// The presentation time in units of `time_base`. Frame `n` of a video has timestamp `n`.
    pub timestamp: i64,
    /// Seconds per timestamp unit: the reciprocal of the frame rate.
    pub time_base: Rational,
    /// The shared code values, R, G and B per pixel, row by row from the top left, with no padding.
    pub samples: SharedSamples,
}

impl SharedFrame {
    /// Converts this frame into an owned [`Frame`], reusing the sample buffer without copying
    /// when no other handle shares it.
    #[must_use]
    pub fn into_frame(self) -> Frame {
        Frame {
            width: self.width,
            height: self.height,
            bit_depth: self.bit_depth,
            colour_encoding: self.colour_encoding,
            timestamp: self.timestamp,
            time_base: self.time_base,
            samples: self.samples.into_samples(),
        }
    }
}

/// The code values of a frame, reference-counted so repeated pictures avoid copying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedSamples(SharedSamplesInner);

#[derive(Debug, Clone, PartialEq, Eq)]
enum SharedSamplesInner {
    Eight(Arc<Vec<u8>>),
    Sixteen(Arc<Vec<u16>>),
}

impl SharedSamples {
    pub(crate) fn from_eight(samples: Vec<u8>) -> Self {
        Self(SharedSamplesInner::Eight(Arc::new(samples)))
    }

    pub(crate) fn from_sixteen(samples: Vec<u16>) -> Self {
        Self(SharedSamplesInner::Sixteen(Arc::new(samples)))
    }

    /// The 8-bit R'G'B' bytes, or `None` for wider bit depths.
    #[must_use]
    pub fn eight(&self) -> Option<&[u8]> {
        match &self.0 {
            SharedSamplesInner::Eight(samples) => Some(samples),
            SharedSamplesInner::Sixteen(_) => None,
        }
    }

    /// The 16-bit R'G'B' code values, or `None` for 8-bit frames.
    #[must_use]
    pub fn sixteen(&self) -> Option<&[u16]> {
        match &self.0 {
            SharedSamplesInner::Eight(_) => None,
            SharedSamplesInner::Sixteen(samples) => Some(samples),
        }
    }

    /// Whether `self` and `other` point to the exact same shared sample buffer.
    #[must_use]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (SharedSamplesInner::Eight(a), SharedSamplesInner::Eight(b)) => Arc::ptr_eq(a, b),
            (SharedSamplesInner::Sixteen(a), SharedSamplesInner::Sixteen(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// Converts these shared samples into owned [`Samples`], moving the buffer without copying
    /// when this is the sole handle.
    #[must_use]
    pub fn into_samples(self) -> Samples {
        match self.0 {
            SharedSamplesInner::Eight(samples) => {
                Samples::Eight(Arc::try_unwrap(samples).unwrap_or_else(|shared| (*shared).clone()))
            }
            SharedSamplesInner::Sixteen(samples) => Samples::Sixteen(
                Arc::try_unwrap(samples).unwrap_or_else(|shared| (*shared).clone()),
            ),
        }
    }
}
