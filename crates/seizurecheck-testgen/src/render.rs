//! Turns a [`VideoDefinition`] into frames, one frame per call.

use std::collections::BTreeMap;
use std::iter::FusedIterator;

use crate::definition::{MIN_BIT_DEPTH, VideoDefinition, pixel_count};
use crate::frame::{Frame, Samples};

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
/// costs only those frames.
#[derive(Debug)]
pub struct Frames<'a> {
    definition: &'a VideoDefinition,
    /// The layer sets that occur, as bits: bit `i` stands for layer `i`.
    cells: Vec<u64>,
    runs: Vec<Run>,
    next: usize,
    end: usize,
}

impl<'a> Frames<'a> {
    /// Splits the frame into runs once, so each frame costs one fill per run. Trace's masks are a
    /// few shapes, which gives a few thousand runs for two million pixels.
    pub(crate) fn new(definition: &'a VideoDefinition) -> Self {
        let pixels = pixel_count(definition.width, definition.height);
        let mut cell_of: BTreeMap<u64, usize> = BTreeMap::new();
        let mut cells = Vec::new();
        let mut runs: Vec<Run> = Vec::new();
        let mut current: Option<u64> = None;
        for pixel in 0..pixels {
            let bits = definition
                .layers
                .iter()
                .enumerate()
                .filter(|(_, layer)| layer.mask.covered()[pixel])
                .fold(0_u64, |bits, (index, _)| bits | (1 << index));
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
        Self {
            definition,
            cells,
            runs,
            next: 0,
            end: definition.frame_count(),
        }
    }

    fn render(&self, index: usize) -> Frame {
        let definition = self.definition;
        let lead_in = usize::try_from(definition.lead_in).expect("a u32 fits in usize");
        let step = index.saturating_sub(lead_in);
        let colours: Vec<[u16; 3]> = self
            .cells
            .iter()
            .map(|&bits| self.colour(bits, step))
            .collect();
        let values = pixel_count(definition.width, definition.height) * 3;
        let samples = if definition.bit_depth == MIN_BIT_DEPTH {
            let mut samples = vec![0_u8; values];
            for run in &self.runs {
                let colour = colours[run.cell]
                    .map(|value| u8::try_from(value).expect("validated against the bit depth"));
                fill(&mut samples, run, colour);
            }
            Samples::Eight(samples)
        } else {
            let mut samples = vec![0_u16; values];
            for run in &self.runs {
                fill(&mut samples, run, colours[run.cell]);
            }
            Samples::Sixteen(samples)
        };
        Frame {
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
        if self.next >= self.end {
            return None;
        }
        let frame = self.render(self.next);
        self.next += 1;
        Some(frame)
    }

    fn nth(&mut self, skip: usize) -> Option<Frame> {
        self.next = self.next.saturating_add(skip).min(self.end);
        self.next()
    }

    fn last(self) -> Option<Self::Item> {
        (self.next < self.end).then(|| self.render(self.end - 1))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.end - self.next;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for Frames<'_> {}

impl FusedIterator for Frames<'_> {}
