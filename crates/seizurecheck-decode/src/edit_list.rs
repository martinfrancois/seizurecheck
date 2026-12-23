//! Applies the edit list of the video track of an MP4 or MOV file to the frames FFmpeg returns.
//!
//! An edit list maps stretches of the track's media onto the presentation (ISO/IEC 14496-12:2015,
//! 8.6.6). FFmpeg applies it only by the time each frame starts, so it leaves out a frame that an
//! edit enters partway, and the frames after it start that much early. seizurecheck opens MP4 files
//! with FFmpeg's `ignore_editlist` option and applies the list here: a frame is shown wherever
//! its stretch of media, from its composition time to the next frame's, overlaps an edit. Forms
//! that players show in different ways get no verdict. Why:
//! `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

// The times of the frames decide the verdicts.
#![deny(clippy::float_arithmetic)]

use crate::error::STREAM_COPY_HINT;
use crate::info::Rational;
use crate::mp4::StoredEditList;
use crate::sequence_starts::InEdits;

/// Why an edit list that starts after its first edit inside a frame is not read.
const LATER_EDIT_INSIDE_A_FRAME: &str = "an edit of the video track's edit list after the first \
    starts inside the time a frame is shown for, and players show such an edit in different ways";

/// Why frames out of the order of their times at the border of an edit are not read.
fn out_of_order_at_an_edit() -> String {
    format!(
        "FFmpeg returns frames of the video track out of the order of their times where an edit \
         of its edit list starts or ends, so seizurecheck cannot tell which frame the edit \
         shows. {STREAM_COPY_HINT}"
    )
}

/// The edits of a video track that seizurecheck applies, in ticks of the track's media.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edits {
    edits: Vec<Edit>,
}

/// One edit that shows media.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edit {
    /// Where the edit starts in the presentation.
    at: i64,
    /// The media time it starts at.
    from: i64,
    /// The media time it ends at, `None` when it runs to the end of the media.
    to: Option<i64>,
}

impl Edit {
    /// Whether the media time `time` lies inside the edit.
    fn holds(self, time: i64) -> bool {
        self.from <= time && self.to.is_none_or(|to| time < to)
    }

    /// The presentation time of the media time `time`, which lies inside the edit or at its
    /// start.
    fn shown_at(self, time: i64) -> Option<i64> {
        self.at.checked_add(time.checked_sub(self.from)?)
    }

    /// How long a frame that starts at the media time `start` and lasts `duration` is shown in
    /// the edit, from the later of `start` and the edit's start until the earlier of its end and
    /// the edit's end. A duration of 0 or less is unknown and stays as it is.
    fn shown_for(self, start: i64, duration: i64) -> Option<i64> {
        if duration <= 0 {
            return Some(duration);
        }
        let end = start.checked_add(duration)?;
        let end = self.to.map_or(end, |to| end.min(to));
        end.checked_sub(start.max(self.from))
    }
}

/// `value` ticks of `from` ticks per second in ticks of `to` ticks per second, rounded to the
/// nearest tick and half a tick away from zero, as FFmpeg's `av_rescale` rounds the durations of
/// edits.
fn rescale(value: u64, to: u32, from: u32) -> Option<i64> {
    let scaled = u128::from(value) * u128::from(to);
    let from = u128::from(from);
    i64::try_from((scaled + from / 2) / from).ok()
}

impl Edits {
    /// The edits of `stored` that seizurecheck applies, for a stream that FFmpeg times in
    /// `time_base`. `Ok(None)` when there is nothing to apply. `avif` says whether the file is
    /// an AVIF image sequence, whose edit list may say that it repeats: seizurecheck repeats every
    /// animated image anyway. An error is the reason seizurecheck does not read the file.
    pub(crate) fn of(
        stored: &StoredEditList,
        time_base: Option<Rational>,
        avif: bool,
    ) -> Result<Option<Self>, String> {
        if stored.edits.is_empty() {
            return Ok(None);
        }
        let per_tick = Rational::new((1, i32::try_from(stored.media_timescale).unwrap_or(0)));
        if per_tick.is_none() || time_base != per_tick {
            return Err(
                "FFmpeg times the video track in another unit than its media header states, \
                 so seizurecheck cannot apply its edit list"
                    .to_owned(),
            );
        }
        if stored.repeats && !avif {
            return Err("the edit list of the video track says that it repeats, \
                 and seizurecheck reads a video file once"
                .to_owned());
        }
        if stored.movie_timescale == 0 {
            return Err("the movie header states a timescale of 0, \
                 so the edits of the video track have no length"
                .to_owned());
        }
        let out_of_range = || "the edit list of the video track holds times too large to read";
        let mut edits: Vec<Edit> = Vec::new();
        let mut at: i64 = 0;
        let count = stored.edits.len();
        for (index, stored_edit) in stored.edits.iter().enumerate() {
            let duration = rescale(
                stored_edit.duration,
                stored.media_timescale,
                stored.movie_timescale,
            )
            .ok_or_else(out_of_range)?;
            if stored_edit.duration == 0 && index + 1 != count {
                return Err(
                    "an edit of the video track before its last edit has no length".to_owned(),
                );
            }
            if stored_edit.media_time == -1 {
                // An empty edit before the first edit that shows media delays the track.
                if !edits.is_empty() {
                    return Err(
                        "the edit list of the video track has an empty edit after an \
                         edit that shows media, and players show it in different ways"
                            .to_owned(),
                    );
                }
                at = at.checked_add(duration).ok_or_else(out_of_range)?;
                continue;
            }
            if stored_edit.media_time < 0 {
                return Err(format!(
                    "an edit of the video track starts at the media time {}, before the media",
                    stored_edit.media_time
                ));
            }
            match (stored_edit.rate_integer, stored_edit.rate_fraction) {
                (1, 0) => {}
                (0, 0) => {
                    return Err(
                        "an edit of the video track holds one picture still for its \
                         time (a dwell), and players play the media on instead"
                            .to_owned(),
                    );
                }
                (integer, fraction) => {
                    // The two halves are one number of 16.16 bits, so the fraction counts up from
                    // the integer part. The rate only names the edit in the message.
                    let rate = i32::from(integer) * 65_536 + i32::from(fraction.cast_unsigned());
                    #[expect(clippy::float_arithmetic, reason = "the rate is only printed")]
                    let rate = f64::from(rate) / 65_536.0;
                    return Err(format!(
                        "an edit of the video track plays the media at the rate {rate}, and \
                         seizurecheck reads only edits that play it at its own rate"
                    ));
                }
            }
            let from = stored_edit.media_time;
            // A last edit of no length runs to the end of the media, as GStreamer and Firefox
            // play it.
            let to = if stored_edit.duration == 0 {
                None
            } else {
                Some(from.checked_add(duration).ok_or_else(out_of_range)?)
            };
            if let Some(before) = edits.last()
                && before.to.is_none_or(|end| from < end)
            {
                return Err(
                    "an edit of the video track shows media that an edit before it \
                     shows too, or media before it, and seizurecheck reads each frame once"
                        .to_owned(),
                );
            }
            edits.push(Edit { at, from, to });
            at = at.checked_add(duration).ok_or_else(out_of_range)?;
        }
        if edits.is_empty() {
            return Err("the edit list of the video track has no edit that shows media".to_owned());
        }
        Ok(Some(Self { edits }))
    }

    /// The index of the edit that holds the media time `time`.
    fn holding(&self, time: i64) -> Option<usize> {
        self.edits.iter().position(|edit| edit.holds(time))
    }

    /// The index of the first edit that starts after the media time `time`.
    fn after(&self, time: i64) -> Option<usize> {
        self.edits.iter().position(|edit| edit.from > time)
    }

    /// Whether the media time `time` lies after the end of the last edit.
    fn after_the_last(&self, time: i64) -> bool {
        self.edits
            .last()
            .and_then(|edit| edit.to)
            .is_some_and(|to| time >= to)
    }

    /// Whether an edit after the first starts between the media times `after` and `before`.
    fn later_edit_between(&self, after: i64, before: i64) -> bool {
        self.edits
            .iter()
            .skip(1)
            .any(|edit| after < edit.from && edit.from < before)
    }
}

/// The time of a frame in ticks of the stream: as FFmpeg returns it, in media time, or as the
/// edit list shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Time {
    /// The presentation timestamp.
    pub(crate) pts: i64,
    /// The timestamp FFmpeg works out from the decoding order, when it has one.
    pub(crate) best_effort: Option<i64>,
    /// How long the frame is shown, 0 or less when unknown.
    pub(crate) duration: i64,
}

/// A frame the edit list shows, with the time it shows it at.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Shown<T> {
    pub(crate) frame: T,
    pub(crate) time: Time,
    /// Whether the frame starts an edit or follows a frame shown in part. The step from the
    /// frame before to this one is then no step of the frame rate.
    pub(crate) after_an_edit_boundary: bool,
}

/// A frame before the start of an edit, which that edit shows in part if the next frame starts
/// after the edit does.
struct Waiting<T> {
    frame: T,
    time: Time,
    /// The index of the edit.
    edit: usize,
}

/// The frame with the latest time FFmpeg has returned, in media time, and the edit that holds
/// it.
#[derive(Clone, Copy)]
struct Latest {
    time: Time,
    edit: Option<usize>,
}

/// The frame shown last, kept until the next frame comes: when it is the last frame of its
/// edit, it is shown until the edit ends, not only for its own duration.
struct Held<T> {
    shown: Shown<T>,
    /// Its composition time.
    start: i64,
    edit: usize,
    /// Whether it was the frame with the latest time when it came.
    latest: bool,
}

/// Turns the frames of a video track, in the order FFmpeg returns them, into the frames its
/// edit list shows.
pub(crate) struct EditedFrames<T> {
    edits: Edits,
    waiting: Option<Waiting<T>>,
    held: Option<Held<T>>,
    latest: Option<Latest>,
    /// The latest media time that a frame with the latest time, or a frame returned after it
    /// with the same time or an earlier one, is shown until by its duration. A frame with a
    /// later time replaces the ones before it on the screen.
    furthest_end: Option<i64>,
    /// The time of the frame that ended the time of a frame shown in part.
    part_ended_at: Option<i64>,
    /// The edit of the frame shown last.
    current: Option<usize>,
    /// Whether the frame shown last was shown in part.
    after_a_part: bool,
}

impl<T> EditedFrames<T> {
    pub(crate) fn new(edits: Edits) -> Self {
        Self {
            edits,
            waiting: None,
            held: None,
            latest: None,
            furthest_end: None,
            part_ended_at: None,
            current: None,
            after_a_part: false,
        }
    }

    /// Whether an edit shows media from before the media time `time`.
    pub(crate) fn shows_media_before(&self, time: i64) -> bool {
        self.edits.edits.iter().any(|edit| edit.from < time)
    }

    /// Whether the edits show the picture of the media time `time`, going by the times of pictures
    /// alone. The duration of a packet can be the step of its decoding time, so it does not count.
    pub(crate) fn shows(&self, time: i64) -> InEdits {
        let edits = &self.edits.edits;
        match self.edits.holding(time) {
            Some(edit) if edits[edit].from < time => InEdits::Shown,
            Some(edit) => InEdits::AtTheStart { edit, time },
            None => self
                .edits
                .after(time)
                .map_or(InEdits::LeftOut, |edit| InEdits::AtTheStart { edit, time }),
        }
    }

    /// Maps a presentation timestamp back to media time when the edit list is a single
    /// contiguous segment covering `presentation_pts`, for verified replay seeking.
    pub(crate) fn media_time_for_presentation(&self, presentation_pts: i64) -> Option<i64> {
        let [edit] = self.edits.edits.as_slice() else {
            return None;
        };
        let offset = presentation_pts.checked_sub(edit.at)?;
        if offset < 0 {
            return None;
        }
        let media = edit.from.checked_add(offset)?;
        edit.to.is_none_or(|to| media < to).then_some(media)
    }

    /// Clears buffered per-frame edit state after a replay seek.
    pub(crate) fn reset_after_seek(&mut self) {
        self.waiting = None;
        self.held = None;
        self.latest = None;
        self.furthest_end = None;
        self.part_ended_at = None;
        self.current = None;
        self.after_a_part = false;
    }

    /// The frames to show when FFmpeg returns `frame` with `time` in media time: none, the
    /// frame shown before, the frame before this one in part, or both. An error is the reason
    /// seizurecheck does not read the file.
    pub(crate) fn frame(&mut self, frame: T, time: Time) -> Result<Vec<Shown<T>>, String> {
        let latest = self.follow(time)?;
        let edit = self.edits.holding(time.pts);
        let mut shown = Vec::new();
        if let Some(held) = self.release(Some(time.pts), edit)? {
            shown.push(held);
        }
        if let Some(waiting) = self.waiting.take()
            && time.pts > self.edits.edits[waiting.edit].from
        {
            shown.push(self.in_part(waiting, Some(time.pts))?);
            self.part_ended_at = Some(time.pts);
        }
        if let Some(edit) = edit {
            let whole = self.whole(frame, time, edit)?;
            self.held = Some(Held {
                shown: whole,
                start: time.pts,
                edit,
                latest,
            });
        } else if let Some(edit) = self.edits.after(time.pts) {
            self.waiting = Some(Waiting { frame, time, edit });
        }
        Ok(shown)
    }

    /// The frames to show after FFmpeg returned the last one: the frame shown before, and the
    /// frame before the start of an edit, when its own duration reaches into the edit.
    pub(crate) fn end(&mut self) -> Result<Vec<Shown<T>>, String> {
        if let Some(last) = self.latest {
            let after_it = |edit: &Edit| edit.from > last.time.pts;
            if last.time.duration <= 0 && self.edits.edits.iter().skip(1).any(after_it) {
                return Err(
                    "the last frame of the video track states no duration, so seizurecheck cannot \
                     tell whether a later edit of its edit list shows it"
                        .to_owned(),
                );
            }
            // A frame with the same time or an earlier one may last longer than the latest.
            let end = self.furthest_end.unwrap_or(last.time.pts);
            if self.edits.later_edit_between(last.time.pts, end) {
                return Err(LATER_EDIT_INSIDE_A_FRAME.to_owned());
            }
        }
        let mut shown: Vec<Shown<T>> = self.release(None, None)?.into_iter().collect();
        let Some(waiting) = self.waiting.take() else {
            return Ok(shown);
        };
        if waiting.time.duration <= 0 {
            return Err(
                "the last frame before an edit of the video track states no duration, \
                 so seizurecheck cannot tell whether the edit shows it"
                    .to_owned(),
            );
        }
        let end = waiting.time.pts.checked_add(waiting.time.duration);
        if end.is_none_or(|end| end > self.edits.edits[waiting.edit].from) {
            shown.push(self.in_part(waiting, end)?);
        }
        Ok(shown)
    }

    /// The frames known to be shown when decoding fails after the frames FFmpeg returned: the
    /// frame shown last, for the time it holds so far, and a frame before the first edit whose
    /// duration takes it into the edit. The checks of [`Self::end`] are left out, because a file
    /// whose decoding fails gets no verdict and these frames only count the frames before the
    /// failure.
    pub(crate) fn before_a_fault(&mut self) -> Vec<Shown<T>> {
        let mut shown: Vec<Shown<T>> = self
            .held
            .take()
            .map(|held| held.shown)
            .into_iter()
            .collect();
        if let Some(waiting) = self.waiting.take() {
            let from = self.edits.edits[waiting.edit].from;
            let end = waiting.time.pts.checked_add(waiting.time.duration);
            if end.is_some_and(|end| end > from) {
                shown.extend(self.in_part(waiting, end).ok());
            }
        }
        shown
    }

    /// Checks the frame FFmpeg returns with `time` against the frames before it, and returns
    /// whether its time is the latest so far. A frame is shown until the next one starts, so a
    /// later edit that starts between the two starts inside the time the first is shown for.
    /// Frames out of the order of their times are left to the clock inside one edit, as without
    /// an edit list, and after the end of the last edit, which shows none of them. Elsewhere
    /// they decide which frame an edit shows.
    fn follow(&mut self, time: Time) -> Result<bool, String> {
        let edit = self.edits.holding(time.pts);
        let advances = self.latest.is_none_or(|latest| time.pts > latest.time.pts);
        let end = (time.duration > 0).then(|| time.pts.saturating_add(time.duration));
        self.furthest_end = if advances {
            end
        } else {
            self.furthest_end.max(end)
        };
        if let Some(latest) = self.latest {
            if time.pts <= latest.time.pts {
                let inside_one_edit = edit.is_some()
                    && edit == latest.edit
                    && self.part_ended_at.is_none_or(|end| time.pts >= end);
                if !inside_one_edit && !self.edits.after_the_last(time.pts) {
                    return Err(out_of_order_at_an_edit());
                }
                return Ok(false);
            }
            if self.edits.later_edit_between(latest.time.pts, time.pts) {
                return Err(LATER_EDIT_INSIDE_A_FRAME.to_owned());
            }
        }
        self.latest = Some(Latest { time, edit });
        Ok(true)
    }

    /// The frame shown last, when FFmpeg returns the next frame at the media time `next` in the
    /// edit `next_edit`, or has returned the last frame. When the next frame lies outside the
    /// edit of the frame shown last, that frame is shown until the edit ends. A frame shown last
    /// whose time is not the latest is one seizurecheck's clock places after the time it carries, so
    /// it is not known how long the edit shows it.
    fn release(
        &mut self,
        next: Option<i64>,
        next_edit: Option<usize>,
    ) -> Result<Option<Shown<T>>, String> {
        let Some(mut held) = self.held.take() else {
            return Ok(None);
        };
        if let (Some(next), Some(to)) = (next, self.edits.edits[held.edit].to)
            && next > held.start
            && next_edit != Some(held.edit)
        {
            if !held.latest {
                return Err(out_of_order_at_an_edit());
            }
            held.shown.time.duration = held.shown.time.duration.max(to - held.start);
        }
        Ok(Some(held.shown))
    }

    /// Shows a frame that starts before an edit and lasts into it, from the start of the edit
    /// until the media time `next`. Only the first edit may start inside a frame.
    fn in_part(&mut self, waiting: Waiting<T>, next: Option<i64>) -> Result<Shown<T>, String> {
        let Waiting { frame, time, edit } = waiting;
        if edit > 0 {
            return Err(LATER_EDIT_INSIDE_A_FRAME.to_owned());
        }
        let shown = self.edits.edits[edit];
        let out_of_range = || "a frame time of the video track is too large to read".to_owned();
        let end = match (next, shown.to) {
            (Some(end), Some(to)) => end.min(to),
            (Some(end), None) => end,
            (None, Some(to)) => to,
            (None, None) => return Err(out_of_range()),
        };
        let duration = end.checked_sub(shown.from).ok_or_else(out_of_range)?;
        self.current = Some(edit);
        self.after_a_part = true;
        Ok(Shown {
            frame,
            time: Time {
                pts: shown.at,
                best_effort: time.best_effort.map(|_| shown.at),
                duration,
            },
            after_an_edit_boundary: true,
        })
    }

    /// Shows a frame whose composition time lies inside the edit `edit`.
    fn whole(&mut self, frame: T, time: Time, edit: usize) -> Result<Shown<T>, String> {
        let shown = self.edits.edits[edit];
        let starts_the_edit = self.current != Some(edit);
        // A frame before it would have to fill the time from the edit's start: the frame before
        // is shown in part, or, at the first edit, nothing is shown yet.
        if starts_the_edit && edit > 0 && time.pts != shown.from {
            return Err(LATER_EDIT_INSIDE_A_FRAME.to_owned());
        }
        let out_of_range = || "a frame time of the video track is too large to read".to_owned();
        let pts = shown.shown_at(time.pts).ok_or_else(out_of_range)?;
        let best_effort = time
            .best_effort
            .map(|best_effort| shown.shown_at(best_effort).ok_or_else(out_of_range))
            .transpose()?;
        let duration = shown
            .shown_for(time.pts, time.duration)
            .ok_or_else(out_of_range)?;
        let after_an_edit_boundary = starts_the_edit || self.after_a_part;
        self.current = Some(edit);
        self.after_a_part = false;
        Ok(Shown {
            frame,
            time: Time {
                pts,
                best_effort,
                duration,
            },
            after_an_edit_boundary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mp4::StoredEdit;

    const EXPECTED_OUT_OF_ORDER: &str = "FFmpeg returns frames of the video track out of the order \
        of their times where an edit of its edit list starts or ends, so seizurecheck cannot tell \
        which frame the edit shows. Frame times like these often come from a cut made with stream \
        copy (`ffmpeg -c copy`). Check the original file with --from and --to, or cut it again and \
        re-encode the video";

    /// An edit list in milliseconds for the movie and the media.
    fn stored(edits: &[(u64, i64, i16)]) -> StoredEditList {
        StoredEditList {
            movie_timescale: 1000,
            media_timescale: 1000,
            repeats: false,
            edits: edits
                .iter()
                .map(|&(duration, media_time, rate)| StoredEdit {
                    duration,
                    media_time,
                    rate_integer: rate,
                    rate_fraction: 0,
                })
                .collect(),
        }
    }

    fn milliseconds() -> Option<Rational> {
        Rational::new((1, 1000))
    }

    fn edits(list: &[(u64, i64, i16)]) -> Result<Option<Edits>, String> {
        Edits::of(&stored(list), milliseconds(), false)
    }

    /// The frames, by their index, the time they are shown at, how long, and whether they
    /// follow an edit boundary, for frames with the given media times and durations.
    fn shown(
        list: &[(u64, i64, i16)],
        frames: &[(i64, i64)],
    ) -> Result<Vec<(usize, i64, i64, bool)>, String> {
        let mut edited = EditedFrames::new(edits(list)?.expect("edits"));
        let mut out = Vec::new();
        let mut take = |shown: Shown<usize>| {
            out.push((
                shown.frame,
                shown.time.pts,
                shown.time.duration,
                shown.after_an_edit_boundary,
            ));
        };
        for (index, &(pts, duration)) in frames.iter().enumerate() {
            let time = Time {
                pts,
                best_effort: Some(pts),
                duration,
            };
            edited.frame(index, time)?.into_iter().for_each(&mut take);
        }
        edited.end()?.into_iter().for_each(&mut take);
        Ok(out)
    }

    /// The frames counted before decoding fails after the given frames, as [`shown`] gives them.
    fn shown_before_a_fault(
        list: &[(u64, i64, i16)],
        frames: &[(i64, i64)],
    ) -> Result<Vec<(usize, i64, i64, bool)>, String> {
        let mut edited = EditedFrames::new(edits(list)?.expect("edits"));
        let mut out = Vec::new();
        for (index, &(pts, duration)) in frames.iter().enumerate() {
            let time = Time {
                pts,
                best_effort: Some(pts),
                duration,
            };
            out.extend(edited.frame(index, time)?);
        }
        out.extend(edited.before_a_fault());
        Ok(out
            .into_iter()
            .map(|shown| {
                (
                    shown.frame,
                    shown.time.pts,
                    shown.time.duration,
                    shown.after_an_edit_boundary,
                )
            })
            .collect())
    }

    /// Ten frames of 100 ms each.
    fn ten_frames() -> Vec<(i64, i64)> {
        (0..10).map(|index| (index * 100, 100)).collect()
    }

    #[test]
    fn a_first_edit_that_starts_inside_a_frame_shows_the_rest_of_it() {
        assert_eq!(
            shown(&[(500, 250, 1)], &ten_frames()),
            Ok(vec![
                (2, 0, 50, true),
                (3, 50, 100, true),
                (4, 150, 100, false),
                (5, 250, 100, false),
                (6, 350, 100, false),
                (7, 450, 50, false),
            ])
        );
    }

    #[test]
    fn an_edit_on_a_frame_boundary_shows_whole_frames() {
        assert_eq!(
            shown(&[(300, 200, 1)], &ten_frames()),
            Ok(vec![
                (2, 0, 100, true),
                (3, 100, 100, false),
                (4, 200, 100, false),
            ])
        );
    }

    #[test]
    fn several_edits_on_frame_boundaries_are_shown_one_after_another() {
        assert_eq!(
            shown(&[(200, 200, 1), (200, 700, 1)], &ten_frames()),
            Ok(vec![
                (2, 0, 100, true),
                (3, 100, 100, false),
                (7, 200, 100, true),
                (8, 300, 100, false),
            ])
        );
    }

    #[test]
    fn a_later_edit_that_starts_inside_a_frame_is_refused() {
        assert_eq!(
            shown(&[(200, 250, 1), (200, 650, 1)], &ten_frames()),
            Err(LATER_EDIT_INSIDE_A_FRAME.to_owned())
        );
        // The second edit starts inside the frame the first one ends in.
        assert_eq!(
            shown(&[(150, 200, 1), (200, 350, 1)], &ten_frames()),
            Err(LATER_EDIT_INSIDE_A_FRAME.to_owned())
        );
    }

    #[test]
    fn a_later_edit_that_starts_inside_a_frame_no_frame_starts_in_is_refused() {
        // The second edit, from 175 ms to 190 ms, lies inside the time frame 1 is shown for.
        assert_eq!(
            shown(&[(150, 0, 1), (15, 175, 1)], &ten_frames()),
            Err(LATER_EDIT_INSIDE_A_FRAME.to_owned())
        );
        // The same inside the last frame, which lasts until 1,000 ms.
        assert_eq!(
            shown(&[(150, 0, 1), (15, 950, 1)], &ten_frames()),
            Err(LATER_EDIT_INSIDE_A_FRAME.to_owned())
        );
        let unknown = [(0, 100), (100, 0)];
        assert!(
            shown(&[(100, 0, 1), (50, 300, 1)], &unknown)
                .is_err_and(|reason| reason.contains("the last frame of the video track"))
        );
    }

    #[test]
    fn frames_out_of_order_at_the_border_of_an_edit_are_refused() {
        // Frame 1 comes before frame 0 in time and waits for the edit in its place.
        let frames = [(300, 100), (210, 100), (400, 100)];
        assert_eq!(
            shown(&[(300, 350, 1)], &frames),
            Err(EXPECTED_OUT_OF_ORDER.to_owned())
        );
        // Inside one edit they are left to the clock.
        assert_eq!(
            shown(&[(500, 0, 1)], &frames),
            Ok(vec![
                (0, 300, 100, true),
                (1, 210, 100, false),
                (2, 400, 100, false),
            ])
        );
    }

    #[test]
    fn frames_out_of_order_that_change_what_an_edit_shows_are_refused() {
        // Frame 2 starts the edit, but frame 1 came first and ended the time of frame 0 in part.
        let frames = [(0, 100), (200, 100), (100, 100)];
        assert_eq!(
            shown(&[(200, 100, 1)], &frames),
            Err(EXPECTED_OUT_OF_ORDER.to_owned())
        );
        // The second edit starts inside frame 2, which came before frame 3 and lasts until 400 ms.
        let frames = [(0, 100), (100, 100), (300, 100), (200, 100)];
        assert_eq!(
            shown(&[(310, 0, 1), (25, 350, 1)], &frames),
            Err(LATER_EDIT_INSIDE_A_FRAME.to_owned())
        );
        // After the end of the last edit, which shows none of them, they change nothing.
        let frames = [(0, 100), (300, 100), (200, 100)];
        assert_eq!(shown(&[(100, 0, 1)], &frames), Ok(vec![(0, 0, 100, true)]));
    }

    #[test]
    fn frames_out_of_order_at_the_end_of_an_edit_are_refused() {
        // Frame 1 repeats the time of frame 0, and the edit ends before frame 2.
        let frames = [(0, 20), (0, 20), (100, 100)];
        assert_eq!(
            shown(&[(80, 0, 1)], &frames),
            Err(EXPECTED_OUT_OF_ORDER.to_owned())
        );
        // A repeated time whose frame lasts into the second edit.
        let frames = [(0, 20), (0, 110)];
        assert_eq!(
            shown(&[(80, 0, 1), (20, 100, 1)], &frames),
            Err(LATER_EDIT_INSIDE_A_FRAME.to_owned())
        );
        // A frame with a later time ends the long one before it, which then reaches no edit.
        let frames = [(100, 120), (120, 20)];
        assert_eq!(
            shown(&[(40, 100, 1), (0, 140, 1)], &frames),
            Ok(vec![(0, 0, 40, true), (1, 20, 20, false)])
        );
    }

    #[test]
    fn the_last_frame_of_an_edit_is_shown_until_the_edit_ends() {
        // Frame 0 states 40 ms, but frame 1 starts only at 100 ms, after the edit ends at 80.
        let frames = [(0, 40), (100, 100)];
        assert_eq!(shown(&[(80, 0, 1)], &frames), Ok(vec![(0, 0, 80, true)]));
        // The last frame FFmpeg returns is shown for its own duration.
        assert_eq!(shown(&[(80, 0, 1)], &[(0, 40)]), Ok(vec![(0, 0, 40, true)]));
    }

    #[test]
    fn a_leading_empty_edit_delays_the_frames() {
        assert_eq!(
            shown(&[(150, -1, 1), (200, 200, 1)], &ten_frames()),
            Ok(vec![(2, 150, 100, true), (3, 250, 100, false)])
        );
    }

    #[test]
    fn an_empty_edit_after_an_edit_that_shows_media_is_refused() {
        let refused = edits(&[(200, 200, 1), (100, -1, 1), (200, 500, 1)]);
        assert!(refused.is_err_and(|reason| reason.contains("empty edit after")));
    }

    #[test]
    fn an_edit_that_ends_inside_a_frame_shows_it_until_the_end_of_the_edit() {
        assert_eq!(
            shown(&[(250, 100, 1)], &ten_frames()),
            Ok(vec![
                (1, 0, 100, true),
                (2, 100, 100, false),
                (3, 200, 50, false),
            ])
        );
    }

    #[test]
    fn a_last_edit_without_a_length_runs_to_the_end_of_the_media() {
        let shown = shown(&[(0, 850, 1)], &ten_frames());
        assert_eq!(shown, Ok(vec![(8, 0, 50, true), (9, 50, 100, true)]));
        assert!(
            edits(&[(0, 100, 1), (100, 500, 1)])
                .is_err_and(|reason| reason.contains("before its last edit has no length"))
        );
        assert!(
            edits(&[(0, -1, 1), (100, 500, 1)])
                .is_err_and(|reason| reason.contains("before its last edit has no length"))
        );
    }

    #[test]
    fn edits_at_another_rate_than_one_are_refused() {
        assert!(edits(&[(300, 200, 0)]).is_err_and(|reason| reason.contains("dwell")));
        assert!(edits(&[(300, 200, -1)]).is_err_and(|reason| reason.contains("the rate -1")));
        assert!(edits(&[(300, 200, 2)]).is_err_and(|reason| reason.contains("the rate 2")));
        let mut half = stored(&[(300, 200, 0)]);
        half.edits[0].rate_fraction = i16::MIN;
        assert!(
            Edits::of(&half, milliseconds(), false)
                .is_err_and(|reason| reason.contains("the rate 0.5,"))
        );
    }

    #[test]
    fn edits_that_go_back_in_the_media_or_overlap_are_refused() {
        assert!(edits(&[(200, 500, 1), (200, 100, 1)]).is_err());
        assert!(edits(&[(200, 100, 1), (200, 250, 1)]).is_err());
        assert!(edits(&[(200, -2, 1)]).is_err());
        assert!(edits(&[(200, -1, 1)]).is_err_and(|reason| reason.contains("no edit that shows")));
    }

    #[test]
    fn a_repeating_edit_list_is_read_only_for_an_animated_image() {
        let mut list = stored(&[(300, 0, 1)]);
        list.repeats = true;
        assert!(Edits::of(&list, milliseconds(), false).is_err());
        assert!(Edits::of(&list, milliseconds(), true).is_ok_and(|edits| edits.is_some()));
    }

    #[test]
    fn a_media_timescale_other_than_the_stream_time_base_is_refused() {
        assert!(Edits::of(&stored(&[(300, 0, 1)]), Rational::new((1, 90_000)), false).is_err());
    }

    #[test]
    fn edit_durations_are_turned_into_media_ticks() {
        let mut list = stored(&[(150, 250, 1)]);
        list.movie_timescale = 600;
        // 150 ticks of 600 per second are 250 ms.
        assert_eq!(
            Edits::of(&list, milliseconds(), false),
            Ok(Some(Edits {
                edits: vec![Edit {
                    at: 0,
                    from: 250,
                    to: Some(500)
                }]
            }))
        );
    }

    #[test]
    fn frames_of_different_durations_are_cut_at_the_edit() {
        let frames = [(0, 50), (50, 150), (200, 50), (250, 150), (400, 100)];
        assert_eq!(
            shown(&[(300, 25, 1)], &frames),
            Ok(vec![
                (0, 0, 25, true),
                (1, 25, 150, true),
                (2, 175, 50, false),
                (3, 225, 75, false),
            ])
        );
    }

    #[test]
    fn the_last_frame_before_an_edit_is_shown_when_its_duration_reaches_into_it() {
        assert_eq!(
            shown(&[(100, 950, 1)], &ten_frames()),
            Ok(vec![(9, 0, 50, true)])
        );
        let unknown = [(0, 100), (100, 0)];
        assert!(
            shown(&[(100, 150, 1)], &unknown).is_err_and(|reason| reason.contains("no duration"))
        );
    }

    #[test]
    fn the_time_of_a_picture_says_whether_an_edit_can_show_it() {
        // The edits show the media from 80 to 200 and from 320 on.
        let list = [(120, 80, 1), (80, 320, 1)];
        let edited = EditedFrames::<()>::new(edits(&list).unwrap().unwrap());
        let shows = [40, 80, 81, 199, 200, 320, 400].map(|time| edited.shows(time));
        let at_the_start = |edit, time| InEdits::AtTheStart { edit, time };
        assert_eq!(
            shows,
            [
                at_the_start(0, 40),
                at_the_start(0, 80),
                InEdits::Shown,
                InEdits::Shown,
                at_the_start(1, 200),
                at_the_start(1, 320),
                InEdits::LeftOut,
            ]
        );
    }

    #[test]
    fn every_frame_shown_before_a_failure_of_the_decoding_is_counted() {
        let four = &ten_frames()[..4];
        // The frame FFmpeg returned last is held until the next one comes.
        assert_eq!(
            shown_before_a_fault(&[(1000, 0, 1)], four),
            Ok(vec![
                (0, 0, 100, true),
                (1, 100, 100, false),
                (2, 200, 100, false),
                (3, 300, 100, false),
            ])
        );
        // A later edit that starts inside the frame held, which the end of the media refuses.
        // The first edit shows 50 ms of that frame.
        assert_eq!(
            shown_before_a_fault(&[(350, 0, 1), (100, 375, 1)], four),
            Ok(vec![
                (0, 0, 100, true),
                (1, 100, 100, false),
                (2, 200, 100, false),
                (3, 300, 50, false),
            ])
        );
        // A frame before the first edit whose duration takes it into the edit.
        assert_eq!(
            shown_before_a_fault(&[(500, 250, 1)], &ten_frames()[..3]),
            Ok(vec![(2, 0, 50, true)])
        );
    }

    #[test]
    fn the_time_worked_out_from_the_decoding_order_moves_with_the_frame() {
        let mut edited = EditedFrames::new(edits(&[(500, 200, 1)]).unwrap().unwrap());
        let time = Time {
            pts: 300,
            best_effort: Some(290),
            duration: 100,
        };
        assert_eq!(edited.frame((), time), Ok(Vec::new()));
        let shown = edited.end().unwrap();
        assert_eq!(shown[0].time.best_effort, Some(90));
    }

    #[test]
    fn an_edit_list_says_whether_it_shows_media_from_before_a_time() {
        let edited: EditedFrames<u32> =
            EditedFrames::new(edits(&[(1000, 400, 1)]).unwrap().unwrap());
        assert!(edited.shows_media_before(401));
        assert!(!edited.shows_media_before(400));
    }
}
