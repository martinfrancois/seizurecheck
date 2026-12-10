//! The still frames of the HTML report: the first frame of each failure, scaled down to at most
//! [`MAX_WIDTH`] pixels wide, with its window, flash area or pattern outlined.
//!
//! The report reads stored pictures captured at flash onsets when available. A second pass
//! supplies any missing stills. A frame of the second pass must have the timestamp the first
//! pass gave it, or the stills could show another picture than the one that failed. Why:
//! `docs/adr/0108-still-frames-come-from-a-second-pass-over-the-file.md`.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;

use seizurecheck_core::analysis::{Bounds, FrameTime};
use seizurecheck_core::colour::Range;
use seizurecheck_core::conversion::rgb_row;
use seizurecheck_core::frame::{BitDepth, Frame};
use seizurecheck_decode::{Options, Presentation, PresentationState, PresentedVideo};
use seizurecheck_report::{Still, StillImage, Time, Window};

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
pub fn read(
    path: &Path,
    options: &Options,
    presentation: Presentation,
    expected: Option<PresentationState>,
    wanted: &[Wanted],
) -> Result<Vec<Still>, NoVerdict> {
    read_with_cache(
        path,
        options,
        presentation,
        expected,
        wanted,
        &BTreeMap::new(),
    )
}

pub(super) fn read_with_cache(
    path: &Path,
    options: &Options,
    presentation: Presentation,
    expected: Option<PresentationState>,
    wanted: &[Wanted],
    saved: &BTreeMap<u64, std::sync::Arc<Frame>>,
) -> Result<Vec<Still>, NoVerdict> {
    let mut images = BTreeMap::new();
    for still in wanted {
        if let Some(frame) = saved
            .get(&still.frame.frame)
            .filter(|frame| frame.timestamp() == still.frame.timestamp)
        {
            images
                .entry(still.frame.frame)
                .or_insert_with(|| scaled(frame));
        }
    }
    let last = wanted
        .iter()
        .filter(|s| !images.contains_key(&s.frame.frame))
        .map(|s| s.frame.frame)
        .max();
    if let Some(last) = last {
        let mut video = PresentedVideo::open_with(path, options, presentation)
            .map_err(|error| NoVerdict::file(path, error))?;
        for index in 0..=last {
            let Some(frame) = video.next() else {
                break;
            };
            let frame = frame.map_err(|error| NoVerdict::file(path, error))?;
            let mut needed = wanted.iter().filter(|still| still.frame.frame == index);
            if let Some(first) = needed.next() {
                if frame.timestamp() != first.frame.timestamp
                    || expected.and_then(|state| state.source_at(index))
                        != video.state().and_then(|state| state.source_at(index))
                {
                    return Err(NoVerdict::file(
                        path,
                        "the second reading of the file, for the still frames, gave another frame \
                     at a failure than the analysis read",
                    ));
                }
                images.insert(index, scaled(&frame));
            }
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
    let to_eight_bits = EightBits::new(format.colour.range, format.bit_depth);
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
    fn new(range: Range, bit_depth: BitDepth) -> Self {
        let black = range.black(bit_depth);
        Self {
            black: u32::from(black),
            span: u32::from(range.white(bit_depth) - black),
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
    use seizurecheck_core::colour::Range;
    use seizurecheck_core::frame::BitDepth;

    fn depth(bits: u8) -> BitDepth {
        BitDepth::new(bits).expect("a depth from 8 to 16 bits")
    }

    #[test]
    fn narrow_range_black_and_white_become_0_and_255() {
        let eight = EightBits::new(Range::Narrow, depth(8));
        assert_eq!(eight.convert(16), 0);
        assert_eq!(eight.convert(235), 255);
        assert_eq!(eight.convert(0), 0);
        assert_eq!(eight.convert(255), 255);
        let ten = EightBits::new(Range::Narrow, depth(10));
        assert_eq!(ten.convert(64), 0);
        assert_eq!(ten.convert(940), 255);
    }

    #[test]
    fn full_range_keeps_8_bits_and_scales_deeper_samples() {
        let eight = EightBits::new(Range::Full, depth(8));
        assert_eq!(eight.convert(128), 128);
        let sixteen = EightBits::new(Range::Full, depth(16));
        assert_eq!(sixteen.convert(65535), 255);
        assert_eq!(sixteen.convert(32896), 128);
    }
}
