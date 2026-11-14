//! The still frames of the HTML report: the first frame of each failure, scaled down to at most
//! [`MAX_WIDTH`] pixels wide, with its window, flash area or pattern outlined.
//!
//! The analysis keeps no frames, so the stills come from a second pass over the file, which stops
//! after the last frame it needs. A frame of the second pass must have the timestamp the first
//! pass gave it, or the stills could show another picture than the one that failed. Why:
//! `docs/adr/0108-still-frames-come-from-a-second-pass-over-the-file.md`.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;

use psecheck_core::analysis::{Bounds, FrameTime};
use psecheck_core::colour::{NARROW_RANGE_BLACK_8_BIT, NARROW_RANGE_LUMA_SPAN_8_BIT, Range};
use psecheck_core::conversion::rgb_row;
use psecheck_core::frame::Frame;
use psecheck_decode::{Options, VideoFile};
use psecheck_report::{Still, StillImage, Time, Window};

use crate::no_verdict::NoVerdict;

/// The widest a still frame is.
const MAX_WIDTH: u32 = 960;

/// A still frame the report needs.
#[derive(Debug, Clone)]
pub struct Wanted {
    /// The identifier of the rule set.
    pub rule_set: String,
    /// The failure's position in the rule set's list.
    pub failure: usize,
    /// The frame to show.
    pub frame: FrameTime,
    /// When the frame is shown.
    pub time: Time,
    /// The part of the frame to outline.
    pub outline: Bounds,
}

/// Reads the file again, with the options of the first reading, and gives a still frame for
/// each wanted one.
pub fn read(path: &Path, options: &Options, wanted: &[Wanted]) -> Result<Vec<Still>, NoVerdict> {
    let Some(last) = wanted.iter().map(|still| still.frame.frame).max() else {
        return Ok(Vec::new());
    };
    let mut images: BTreeMap<u64, Scaled> = BTreeMap::new();
    let video =
        VideoFile::open_with(path, options).map_err(|error| NoVerdict::file(path, error))?;
    for (index, frame) in (0..=last).zip(video) {
        let frame = frame.map_err(|error| NoVerdict::file(path, error))?;
        let mut needed = wanted.iter().filter(|still| still.frame.frame == index);
        if let Some(first) = needed.next() {
            if frame.timestamp() != first.frame.timestamp {
                return Err(NoVerdict::file(
                    path,
                    "the second reading of the file, for the still frames, gave another frame \
                     at a failure than the analysis read",
                ));
            }
            images.insert(index, scaled(&frame));
        }
    }
    wanted
        .iter()
        .map(|still| {
            let image = images.get(&still.frame.frame).ok_or_else(|| {
                NoVerdict::file(
                    path,
                    "the second reading of the file, for the still frames, ended before a \
                     failure",
                )
            })?;
            Ok(Still {
                rule_set: still.rule_set.clone(),
                failure: still.failure,
                time: still.time,
                image: image.image.clone(),
                outline: outline(still.outline, image),
            })
        })
        .collect()
}

/// A frame scaled down by a whole factor.
#[derive(Debug, Clone)]
struct Scaled {
    image: StillImage,
    factor: u32,
}

/// The frame as 8-bit R'G'B', each block of `factor` by `factor` pixels averaged into one, with
/// the smallest factor that makes it at most [`MAX_WIDTH`] wide. A block at the right or bottom
/// edge can be smaller and is averaged over the pixels it has.
fn scaled(frame: &Frame) -> Scaled {
    let format = *frame.format();
    let factor = format.width.div_ceil(MAX_WIDTH).max(1);
    let width = format.width.div_ceil(factor);
    let height = format.height.div_ceil(factor);
    let columns = usize::try_from(width).expect("a still fits in memory");
    let rows = usize::try_from(height).expect("a still fits in memory");
    let mut sums = vec![[0u32; 3]; columns * rows];
    let mut counts = vec![0u32; columns * rows];
    let to_eight_bits = EightBits::new(format.colour.range, format.bit_depth.max_code());
    let block = usize::try_from(factor).expect("a small factor");
    let mut row = Vec::new();
    for y in 0..usize::try_from(format.height).expect("a frame fits in memory") {
        rgb_row(frame, y, &mut row);
        let base = (y / block) * columns;
        for (x, pixel) in row.iter().enumerate() {
            let at = base + x / block;
            for (sum, &value) in sums[at].iter_mut().zip(pixel) {
                *sum += u32::from(to_eight_bits.convert(value));
            }
            counts[at] += 1;
        }
    }
    let rgb = sums
        .iter()
        .zip(&counts)
        .flat_map(|(sum, &count)| {
            sum.map(|total| {
                u8::try_from((total + count / 2) / count).expect("an average of bytes is a byte")
            })
        })
        .collect();
    Scaled {
        image: StillImage {
            width: NonZeroU32::new(width).expect("a frame has columns"),
            height: NonZeroU32::new(height).expect("a frame has rows"),
            rgb,
        },
        factor,
    }
}

/// Code values of any range and depth as 8-bit full-range values for display.
#[derive(Debug, Clone, Copy)]
struct EightBits {
    black: u32,
    span: u32,
}

impl EightBits {
    fn new(range: Range, max_code: u16) -> Self {
        match range {
            Range::Full => Self {
                black: 0,
                span: u32::from(max_code),
            },
            // Black and white of 8 bits, scaled to the depth.
            Range::Narrow => {
                let scale = (u32::from(max_code) + 1) / 256;
                Self {
                    black: NARROW_RANGE_BLACK_8_BIT * scale,
                    span: NARROW_RANGE_LUMA_SPAN_8_BIT * scale,
                }
            }
        }
    }

    fn convert(self, value: u16) -> u8 {
        let above_black = u32::from(value).saturating_sub(self.black).min(self.span);
        u8::try_from((above_black * 255 + self.span / 2) / self.span)
            .expect("a value at most the span scales to at most 255")
    }
}

/// The outline in the still's pixels: the blocks the bounds touch.
fn outline(bounds: Bounds, scaled: &Scaled) -> Option<Window> {
    let factor = scaled.factor;
    let left = bounds.left / factor;
    let top = bounds.top / factor;
    let right = bounds.right.div_ceil(factor).min(scaled.image.width.get());
    let bottom = bounds
        .bottom
        .div_ceil(factor)
        .min(scaled.image.height.get());
    Some(Window {
        x: left,
        y: top,
        width: NonZeroU32::new(right.checked_sub(left)?)?,
        height: NonZeroU32::new(bottom.checked_sub(top)?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::EightBits;
    use psecheck_core::colour::Range;

    #[test]
    fn narrow_range_black_and_white_become_0_and_255() {
        let eight = EightBits::new(Range::Narrow, 255);
        assert_eq!(eight.convert(16), 0);
        assert_eq!(eight.convert(235), 255);
        assert_eq!(eight.convert(0), 0);
        assert_eq!(eight.convert(255), 255);
        let ten = EightBits::new(Range::Narrow, 1023);
        assert_eq!(ten.convert(64), 0);
        assert_eq!(ten.convert(940), 255);
    }

    #[test]
    fn full_range_keeps_8_bits_and_scales_deeper_samples() {
        let eight = EightBits::new(Range::Full, 255);
        assert_eq!(eight.convert(128), 128);
        let sixteen = EightBits::new(Range::Full, 65535);
        assert_eq!(sixteen.convert(65535), 255);
        assert_eq!(sixteen.convert(32896), 128);
    }
}
