//! A rendered frame.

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
