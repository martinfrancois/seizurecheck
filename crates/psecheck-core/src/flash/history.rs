//! One value per pixel and frame, for the newest frame and the frames before
//! it that its lookback reaches.

use std::collections::VecDeque;

use super::clock::FrameNumber;

/// The planes of one per-pixel value over the newest frames.
///
/// A frame is dropped once the newest frame's lookback no longer reaches it,
/// and only then: the time of the next frame decides which earlier frames it
/// compares with, so the drop waits for that frame. How many planes that
/// keeps follows from the lookbacks of the caller and the frame times.
#[derive(Debug)]
pub(crate) struct History<T> {
    /// The pixels of a frame.
    pixels: usize,
    /// The frames, oldest first, with the newest frame last.
    frames: VecDeque<(FrameNumber, Vec<T>)>,
}

impl<T: Copy + Default> History<T> {
    /// The planes of frames with `pixels` pixels.
    pub(crate) fn new(pixels: usize) -> Self {
        Self {
            pixels,
            frames: VecDeque::new(),
        }
    }

    /// Drops the frames older than `keep_from` and adds frame `number` as the
    /// newest, with a plane whose values [`Self::now_mut`] then sets. The
    /// plane of a dropped frame takes the new frame, so that the history
    /// holds no more planes than the lookback reaches.
    pub(crate) fn start_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        let mut spare = None;
        while let Some((_, plane)) = self.frames.pop_front_if(|(oldest, _)| *oldest < keep_from) {
            spare = Some(plane);
        }
        // A plane taken over from a dropped frame has the right size, and the
        // values of the new frame overwrite all of it.
        let plane = spare.unwrap_or_else(|| vec![T::default(); self.pixels]);
        self.frames.push_back((number, plane));
    }

    /// The newest frame.
    pub(crate) fn now(&self) -> &[T] {
        self.frames
            .back()
            .map_or(&[], |(_, plane)| plane.as_slice())
    }

    /// The newest frame, to set its values.
    pub(crate) fn now_mut(&mut self) -> &mut [T] {
        self.frames
            .back_mut()
            .map_or(&mut [], |(_, plane)| plane.as_mut_slice())
    }

    /// The frames before the newest one from frame `from` on, newest first.
    pub(crate) fn since(&self, from: FrameNumber) -> impl Iterator<Item = &[T]> {
        self.frames
            .iter()
            .rev()
            .skip(1)
            .take_while(move |(frame, _)| *frame >= from)
            .map(|(_, plane)| plane.as_slice())
    }
}
