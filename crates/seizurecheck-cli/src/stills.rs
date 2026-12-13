//! The still frames of the HTML report: the first frame of each failure, scaled down to at most
//! [`MAX_WIDTH`] pixels wide, with its window, flash area or pattern outlined.
//!
//! The report uses thumbnails captured at flash and pattern starts. A separate decode
//! supplies any missing stills. A frame of the second pass must have the timestamp the first
//! pass gave it, or the stills could show another picture than the one that failed. Why:
//! `docs/adr/0108-still-frames-come-from-a-second-pass-over-the-file.md`.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;

use seizurecheck_core::analysis::{Bounds, FrameTime};
use seizurecheck_core::colour::Range;
use seizurecheck_core::conversion::rgb_row;
use seizurecheck_core::frame::{BitDepth, Frame, Timestamp};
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
        Pictures::default(),
    )
}

/// One thumbnail per source position. Keep the source timestamp so the
/// report can reject a mismatched cache entry and read the frame again.
#[derive(Default)]
pub(super) struct Pictures {
    remaining: u64,
    images: BTreeMap<u64, (Timestamp, Scaled)>,
}

impl Pictures {
    pub(super) fn new(bytes: u64) -> Self {
        Self {
            remaining: bytes,
            images: BTreeMap::new(),
        }
    }

    pub(super) fn capture(&mut self, position: u64, frame: &Frame) {
        if self.images.contains_key(&position) {
            return;
        }
        let format = frame.format();
        let factor = format.width.div_ceil(MAX_WIDTH).max(1);
        let width = u64::from(format.width.div_ceil(factor));
        let height = u64::from(format.height.div_ceil(factor));
        let bytes = width * height * 3;
        // The fallback decoder stops at the last missing frame. Retaining
        // the newest positions minimizes that extra prefix even when replay
        // presents earlier pattern failures after the flash pass.
        if self.remaining < bytes
            && self
                .images
                .first_key_value()
                .is_some_and(|(&oldest, (_, image))| {
                    position > oldest && image.image.rgb.len() as u64 == bytes
                })
        {
            self.images.pop_first();
            self.remaining += bytes;
        }
        if self.remaining >= bytes {
            self.images
                .insert(position, (frame.timestamp(), scaled(frame)));
            self.remaining -= bytes;
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "reads uncached stills via keyframe seeking with verified sequential fallback"
)]
pub(super) fn read_with_cache(
    path: &Path,
    options: &Options,
    presentation: Presentation,
    expected: Option<PresentationState>,
    wanted: &[Wanted],
    mut saved: Pictures,
) -> Result<Vec<Still>, NoVerdict> {
    const SEEK_THRESHOLD: u64 = 250;
    let mut images = BTreeMap::new();
    for still in wanted {
        if let Some((timestamp, image)) = saved.images.remove(&still.frame.frame)
            && timestamp == still.frame.timestamp
        {
            images.insert(still.frame.frame, image);
        }
    }
    drop(saved);
    let mut missing = BTreeMap::new();
    for still in wanted {
        if !images.contains_key(&still.frame.frame) {
            missing
                .entry(still.frame.frame)
                .or_insert(still.frame.timestamp);
        }
    }
    if let Some((&last, _)) = missing.last_key_value() {
        let mut video = PresentedVideo::open_with(path, options, presentation)
            .map_err(|error| NoVerdict::file(path, error))?;
        let can_seek = presentation == Presentation::StoredPictures && expected.is_none();
        let mut position = 0_u64;
        if can_seek {
            let mut fell_back = false;
            for (&target_index, &timestamp) in &missing {
                if target_index.saturating_sub(position) >= SEEK_THRESHOLD {
                    if let Some(frame) = video.seek_replay_to(timestamp) {
                        if frame.timestamp() != timestamp {
                            return Err(NoVerdict::file(
                                path,
                                "the second reading of the file, for the still frames, gave \
                                 another frame at a failure than the analysis read",
                            ));
                        }
                        images.entry(target_index).or_insert_with(|| scaled(&frame));
                        position = target_index + 1;
                        continue;
                    }
                    fell_back = true;
                    break;
                }
                while position < target_index {
                    let Some(frame) = video.next() else {
                        break;
                    };
                    frame.map_err(|error| NoVerdict::file(path, error))?;
                    position += 1;
                }
                if position != target_index {
                    break;
                }
                let Some(frame) = video.next() else {
                    break;
                };
                let frame = frame.map_err(|error| NoVerdict::file(path, error))?;
                if frame.timestamp() != timestamp {
                    return Err(NoVerdict::file(
                        path,
                        "the second reading of the file, for the still frames, gave another frame \
                         at a failure than the analysis read",
                    ));
                }
                images.entry(target_index).or_insert_with(|| scaled(&frame));
                position += 1;
            }
            if fell_back {
                video = PresentedVideo::open_with(path, options, presentation)
                    .map_err(|error| NoVerdict::file(path, error))?;
                for index in 0..=last {
                    let Some(frame) = video.next() else {
                        break;
                    };
                    let frame = frame.map_err(|error| NoVerdict::file(path, error))?;
                    if let Some(&timestamp) = missing.get(&index) {
                        if frame.timestamp() != timestamp {
                            return Err(NoVerdict::file(
                                path,
                                "the second reading of the file, for the still frames, gave \
                                 another frame at a failure than the analysis read",
                            ));
                        }
                        images.entry(index).or_insert_with(|| scaled(&frame));
                    }
                }
            }
        } else {
            for index in 0..=last {
                let Some(frame) = video.next() else {
                    break;
                };
                let frame = frame.map_err(|error| NoVerdict::file(path, error))?;
                if let Some(&timestamp) = missing.get(&index) {
                    if frame.timestamp() != timestamp
                        || expected.and_then(|state| state.source_at(index))
                            != video.state().and_then(|state| state.source_at(index))
                    {
                        return Err(NoVerdict::file(
                            path,
                            "the second reading of the file, for the still frames, gave another \
                             frame at a failure than the analysis read",
                        ));
                    }
                    images.entry(index).or_insert_with(|| scaled(&frame));
                }
            }
        }
    }
    // Transfer the buffer to its last occurrence. Only earlier references
    // to the same frame need a copy.
    let last_use: BTreeMap<_, _> = wanted
        .iter()
        .enumerate()
        .map(|(i, w)| (w.frame.frame, i))
        .collect();
    wanted
        .iter()
        .enumerate()
        .map(|(index, still)| {
            let frame = still.frame.frame;
            let image = if last_use[&frame] == index {
                images.remove(&frame)
            } else {
                images.get(&frame).cloned()
            };
            let image = image.ok_or_else(|| {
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
                outline: outline(still.outline, &image),
                image: image.image,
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
    let format = frame.format();
    if format.width.div_ceil(MAX_WIDTH) == 2
        && format.bit_depth.bits() == 8
        && format.width.is_multiple_of(2)
        && format.height.is_multiple_of(2)
    {
        return half_size(frame);
    }
    scaled_blocks(frame)
}

/// Convert before averaging, with the same rounding as the general scaler.
/// Two source rows are enough for whole two-by-two blocks.
fn half_size(frame: &Frame) -> Scaled {
    let format = *frame.format();
    let convert = EightBits::new(format.colour.range, format.bit_depth);
    let levels: [u16; 256] = std::array::from_fn(|i| {
        u16::from(convert.convert(u16::try_from(i).expect("an 8-bit value")))
    });
    let width = format.width / 2;
    let height = format.height / 2;
    let mut above = Vec::new();
    let mut below = Vec::new();
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height as usize {
        rgb_row(frame, 2 * y, &mut above);
        rgb_row(frame, 2 * y + 1, &mut below);
        for (a, b) in above
            .as_chunks::<2>()
            .0
            .iter()
            .zip(below.as_chunks::<2>().0)
        {
            for c in 0..3 {
                let sum = levels[usize::from(a[0][c])]
                    + levels[usize::from(a[1][c])]
                    + levels[usize::from(b[0][c])]
                    + levels[usize::from(b[1][c])];
                rgb.push(u8::try_from((sum + 2) / 4).expect("average of four bytes"));
            }
        }
    }
    Scaled {
        image: StillImage {
            width: NonZeroU32::new(width).expect("a frame has columns"),
            height: NonZeroU32::new(height).expect("a frame has rows"),
            rgb,
        },
        factor: 2,
    }
}

fn scaled_blocks(frame: &Frame) -> Scaled {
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
