//! One value per pixel and frame, for the newest frame and the frames before
//! it that its lookback reaches.

use std::collections::VecDeque;
use std::sync::Arc;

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
    frames: VecDeque<(FrameNumber, Arc<Vec<T>>)>,
    /// One uniquely owned plane retained from an evicted frame to reuse on the
    /// next non-repeat frame without triggering OS allocation and page faults.
    spare: Option<Vec<T>>,
}

impl<T: Copy + Default> History<T> {
    /// The planes of frames with `pixels` pixels.
    pub(crate) fn new(pixels: usize) -> Self {
        Self {
            pixels,
            frames: VecDeque::new(),
            spare: None,
        }
    }

    /// Drops frames older than `keep_from`, retaining at most one uniquely
    /// owned buffer in `self.spare` for reuse.
    fn evict_before(&mut self, keep_from: FrameNumber) {
        while let Some((_, plane)) = self.frames.pop_front_if(|(oldest, _)| *oldest < keep_from) {
            if self.spare.is_none()
                && let Ok(buffer) = Arc::try_unwrap(plane)
            {
                self.spare = Some(buffer);
            }
        }
    }

    /// Drops the frames older than `keep_from` and adds frame `number` as the
    /// newest, with a plane whose values [`Self::now_mut`] then sets. The
    /// plane of a dropped frame takes the new frame, so that the history
    /// holds no more planes than the lookback reaches.
    pub(crate) fn start_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.evict_before(keep_from);
        // A plane taken over from a dropped frame has the right size, and the
        // values of the new frame overwrite all of it.
        let plane = self
            .spare
            .take()
            .unwrap_or_else(|| vec![T::default(); self.pixels]);
        self.frames.push_back((number, Arc::new(plane)));
    }

    /// Records the previous plane at a new frame number without copying its samples.
    /// The caller has compared the two frames and the lookback retains the previous one.
    pub(crate) fn repeat_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.evict_before(keep_from);
        let (_, previous) = self
            .frames
            .back()
            .expect("the previous frame is in the lookback");
        self.frames.push_back((number, Arc::clone(previous)));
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
            .map_or(&mut [], |(_, plane)| Arc::make_mut(plane).as_mut_slice())
    }

    /// The frame immediately before the newest (when its frame number is
    /// `before`), together with the newest frame to write.
    pub(crate) fn previous_and_now_mut(&mut self, before: FrameNumber) -> (Option<&[T]>, &mut [T]) {
        let slice = self.frames.make_contiguous();
        let Some(((_, now), rest)) = slice.split_last_mut() else {
            return (None, &mut []);
        };
        let previous = rest
            .last()
            .filter(|(frame, _)| *frame == before)
            .map(|(_, plane)| plane.as_slice());
        (previous, Arc::make_mut(now).as_mut_slice())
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

#[cfg(test)]
mod tests {
    use super::History;

    #[test]
    fn repeats_keep_their_frame_numbers_and_share_the_original_plane() {
        let mut history = History::<u16>::new(2);
        history.start_frame(1, 1);
        history.now_mut().copy_from_slice(&[3, 4]);
        let original = history.now().as_ptr();
        history.repeat_frame(2, 1);
        history.repeat_frame(3, 2);
        assert_eq!(history.now().as_ptr(), original);
        history.start_frame(4, 2);
        history.now_mut().copy_from_slice(&[5, 6]);
        assert_eq!(history.since(2).collect::<Vec<_>>(), [&[3, 4], &[3, 4]]);
        history.repeat_frame(5, 4);
        assert_eq!(history.since(1).collect::<Vec<_>>(), [&[5, 6]]);
    }

    #[test]
    fn buffer_evicted_on_repeat_is_reused_on_next_start_frame() {
        let mut history = History::<u16>::new(4);
        history.start_frame(1, 1);
        history.now_mut().copy_from_slice(&[1, 2, 3, 4]);
        let evicted_ptr = history.now().as_ptr();
        history.start_frame(2, 1);
        history.now_mut().copy_from_slice(&[5, 6, 7, 8]);
        // Repeat evicts frame 1 (uniquely owned) into `spare`.
        history.repeat_frame(3, 2);
        // Next new frame keeps frame 2..3 (shared), so it must reuse frame 1's buffer.
        history.start_frame(4, 2);
        assert_eq!(history.now().as_ptr(), evicted_ptr);
    }
}
