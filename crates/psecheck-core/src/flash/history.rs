//! One value per pixel and frame, for the newest frame and the frames before
//! it that a lookback can still reach.

use std::collections::VecDeque;

use super::clock::FrameNumber;

/// The planes of one per-pixel value over the newest frames.
#[derive(Debug)]
pub(crate) struct History<T> {
    /// The pixels of a frame.
    pixels: usize,
    /// The newest frame, row by row.
    now: Vec<T>,
    /// The frames before it, oldest first.
    earlier: VecDeque<(FrameNumber, Vec<T>)>,
}

impl<T> History<T> {
    /// The planes of frames with `pixels` pixels.
    pub(crate) fn new(pixels: usize) -> Self {
        Self {
            pixels,
            now: Vec::new(),
            earlier: VecDeque::new(),
        }
    }

    /// Empties the newest frame, before the values of the next one arrive.
    /// A new buffer gets room for exactly one frame, so that it never grows
    /// and holds no more than it needs.
    pub(crate) fn start_frame(&mut self) {
        self.now.clear();
        self.now.reserve_exact(self.pixels);
    }

    /// Adds the value of the next pixel of the newest frame.
    pub(crate) fn push(&mut self, value: T) {
        self.now.push(value);
    }

    /// The newest frame.
    pub(crate) fn now(&self) -> &[T] {
        &self.now
    }

    /// The frames before the newest one from frame `from` on, newest first.
    pub(crate) fn since(&self, from: FrameNumber) -> impl Iterator<Item = &[T]> {
        self.earlier
            .iter()
            .rev()
            .take_while(move |(frame, _)| *frame >= from)
            .map(|(_, plane)| plane.as_slice())
    }

    /// Files the newest frame as `number` and drops the frames older than
    /// `keep_from`. The buffer of a dropped frame takes the next frame.
    pub(crate) fn keep(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        let mut spare = Vec::new();
        while let Some((_, plane)) = self.earlier.pop_front_if(|(oldest, _)| *oldest < keep_from) {
            spare = plane;
        }
        let newest = core::mem::replace(&mut self.now, spare);
        self.earlier.push_back((number, newest));
    }
}

impl<T: Copy> History<T> {
    /// Adds the values of the next pixels of the newest frame.
    pub(crate) fn extend_from_slice(&mut self, values: &[T]) {
        self.now.extend_from_slice(values);
    }
}
