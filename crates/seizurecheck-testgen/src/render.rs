//! Turns a [`VideoDefinition`] into frames, one frame per call.

use std::collections::BTreeMap;
use std::iter::FusedIterator;

use crate::definition::{MIN_BIT_DEPTH, VideoDefinition, pixel_count};
use crate::frame::{Frame, SharedFrame, SharedSamples};

/// A stretch of pixels, consecutive in row order, that the same set of layers covers.
#[derive(Debug)]
struct Run {
    start: usize,
    len: usize,
    cell: usize,
}

/// The frames of a [`VideoDefinition`], rendered when the iterator reaches them.
///
/// [`Iterator::nth`] skips frames without rendering them, so picking a few frames of a long video
/// costs only those frames. Frames with the same resolved cell colours reuse their rendered
/// samples.
#[derive(Debug)]
pub struct Frames<'a> {
    definition: &'a VideoDefinition,
    /// The layer sets that occur, as bits: bit `i` stands for layer `i`.
    cells: Vec<u64>,
    runs: Vec<Run>,
    next: usize,
    end: usize,
    cache_limit: usize,
    cache: Vec<(Vec<[u16; 3]>, SharedSamples)>,
}

impl<'a> Frames<'a> {
    /// Splits the frame into runs once, so each frame costs one fill per run. Trace's masks are a
    /// few shapes, which gives a few thousand runs for two million pixels.
    pub(crate) fn new(definition: &'a VideoDefinition) -> Self {
        let pixels = pixel_count(definition.width, definition.height);
        let mut cells = Vec::new();
        let mut runs: Vec<Run> = Vec::new();
        let masks: Vec<&[bool]> = definition
            .layers
            .iter()
            .map(|layer| layer.mask.covered())
            .collect();
        if let [only] = masks.as_slice() {
            let mut cell_of = [usize::MAX; 2];
            let mut start = 0;
            while start < pixels {
                let covered = only[start];
                let mut end = start + 1;
                while end < pixels && only[end] == covered {
                    end += 1;
                }
                let slot = usize::from(covered);
                let cell = if cell_of[slot] == usize::MAX {
                    let index = cells.len();
                    cells.push(u64::from(covered));
                    cell_of[slot] = index;
                    index
                } else {
                    cell_of[slot]
                };
                runs.push(Run {
                    start,
                    len: end - start,
                    cell,
                });
                start = end;
            }
        } else {
            let mut cell_of: BTreeMap<u64, usize> = BTreeMap::new();
            let mut current: Option<u64> = None;
            for pixel in 0..pixels {
                let mut bits = 0_u64;
                for (index, mask) in masks.iter().enumerate() {
                    if mask[pixel] {
                        bits |= 1 << index;
                    }
                }
                if current == Some(bits) {
                    runs.last_mut().expect("a run is open").len += 1;
                    continue;
                }
                current = Some(bits);
                let cell = *cell_of.entry(bits).or_insert_with(|| {
                    cells.push(bits);
                    cells.len() - 1
                });
                runs.push(Run {
                    start: pixel,
                    len: 1,
                    cell,
                });
            }
        }
        // Ten 1080p RGB8 pictures fit in 64 MiB. Keep fewer larger pictures,
        // and allow one previous picture even when it alone exceeds the budget.
        let bytes = u64::from(definition.width)
            .saturating_mul(u64::from(definition.height))
            .saturating_mul(if definition.bit_depth == MIN_BIT_DEPTH {
                3
            } else {
                6
            });
        let cache_limit = ((64 << 20) / usize::try_from(bytes).unwrap_or(usize::MAX)).clamp(1, 10);
        Self {
            definition,
            cells,
            runs,
            next: 0,
            end: definition.frame_count(),
            cache_limit,
            cache: Vec::new(),
        }
    }

    /// Advances the iterator and returns the next frame with shared sample storage, avoiding
    /// copying repeated pictures.
    pub fn next_shared(&mut self) -> Option<SharedFrame> {
        if self.next >= self.end {
            return None;
        }
        let frame = self.render_shared(self.next);
        self.next += 1;
        Some(frame)
    }

    fn render_shared(&mut self, index: usize) -> SharedFrame {
        let definition = self.definition;
        let lead_in = usize::try_from(definition.lead_in).expect("a u32 fits in usize");
        let step = index.saturating_sub(lead_in);
        let colours: Vec<[u16; 3]> = self
            .cells
            .iter()
            .map(|&bits| self.colour(bits, step))
            .collect();
        let samples = if let Some((_, cached)) =
            self.cache.iter().find(|(before, _)| *before == colours)
        {
            cached.clone()
        } else {
            let values = pixel_count(definition.width, definition.height) * 3;
            let samples = if definition.bit_depth == MIN_BIT_DEPTH {
                let mut samples = vec![0_u8; values];
                for run in &self.runs {
                    let colour = colours[run.cell]
                        .map(|value| u8::try_from(value).expect("validated against the bit depth"));
                    fill(&mut samples, run, colour);
                }
                SharedSamples::from_eight(samples)
            } else {
                let mut samples = vec![0_u16; values];
                for run in &self.runs {
                    fill(&mut samples, run, colours[run.cell]);
                }
                SharedSamples::from_sixteen(samples)
            };
            if self.cache_limit > 0 {
                if self.cache.len() == self.cache_limit {
                    self.cache.remove(0);
                }
                self.cache.push((colours, samples.clone()));
            }
            samples
        };
        SharedFrame {
            width: definition.width,
            height: definition.height,
            bit_depth: definition.bit_depth,
            colour_encoding: definition.colour_encoding,
            timestamp: i64::try_from(index).expect("a frame index fits in i64"),
            time_base: definition.frame_rate.reciprocal(),
            samples,
        }
    }

    /// The colour of a pixel covered by the layers in `bits`: the last of them drawn in this step
    /// of the sequence, or the background.
    fn colour(&self, bits: u64, step: usize) -> [u16; 3] {
        self.definition
            .layers
            .iter()
            .enumerate()
            .rev()
            .filter(|(index, _)| bits & (1 << index) != 0)
            .find_map(|(_, layer)| layer.colours.get(step).copied().flatten())
            .unwrap_or(self.definition.background)
    }
}

/// Writes `colour` into every pixel of `run`, doubling the filled part with each copy.
fn fill<T: Copy>(samples: &mut [T], run: &Run, colour: [T; 3]) {
    let target = &mut samples[run.start * 3..(run.start + run.len) * 3];
    target[..3].copy_from_slice(&colour);
    let mut filled = 3;
    while filled < target.len() {
        let count = filled.min(target.len() - filled);
        target.copy_within(..count, filled);
        filled += count;
    }
}

impl Iterator for Frames<'_> {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        self.next_shared().map(SharedFrame::into_frame)
    }

    fn nth(&mut self, skip: usize) -> Option<Frame> {
        self.next = self.next.saturating_add(skip).min(self.end);
        self.next()
    }

    fn last(mut self) -> Option<Self::Item> {
        (self.next < self.end).then(|| self.render_shared(self.end - 1).into_frame())
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.end - self.next;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for Frames<'_> {}

impl FusedIterator for Frames<'_> {}
