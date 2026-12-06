//! The frame delays of an animated image as a browser shows them.
//!
//! Chromium, Firefox and Safari show a frame whose delay is 10 ms or less for 100 ms, in every
//! format of animated image. Chromium and Firefox count GIF, APNG and WebP delays in whole
//! milliseconds first and Safari tests below 11 ms, so a delay of those formats under 11 ms is
//! shown for 100 ms everywhere. Chromium keeps an AVIF delay between 10 and 11 ms as it is, so an
//! AVIF delay is lengthened only at 10 ms or less. A delay of 0 does not reach this module:
//! FFmpeg's GIF and WebP readers give it 100 ms, and so does its APNG reader with the
//! `default_fps` seizurecheck sets. Why:
//! `docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

use crate::error::TimestampProblem;
use crate::info::Rational;
use crate::timing::{StoredTime, greatest_common_divisor};

/// A browser shows a frame whose delay it takes as too short for one frame at this many frames
/// per second, 100 ms.
pub(crate) const SHOWN_FRAMES_PER_SECOND: u16 = 10;

/// A delay of a GIF, an APNG or an animated WebP shorter than this, in seconds, is shown for
/// 100 ms.
const IMAGE_LIMIT: (i64, i64) = (11, 1000);

/// A delay of an AVIF sequence as long as this or shorter, in seconds, is shown for 100 ms.
const AVIF_SEQUENCE_LIMIT: (i64, i64) = (10, 1000);

/// Which delays count as too short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    /// GIF, APNG or animated WebP: under 11 ms.
    Image,
    /// An AVIF sequence: 10 ms or less.
    AvifSequence,
}

/// Lengthens the short delays of the frames of one animated image, and moves every later frame
/// of the pass by what they gain.
#[derive(Clone, Debug)]
pub(crate) struct ShownDelays {
    format: Format,
    /// The time base the clock reads, `seconds / ticks`: the stream's, or a finer one that holds
    /// 100 ms as a whole number of ticks.
    seconds: i64,
    ticks: i64,
    /// Ticks of that time base per tick of the stream.
    per_stored_tick: i64,
    /// 100 ms in ticks of that time base. Where no time base of 32 bits holds both a tick of the
    /// stream and 100 ms, the stream's stays, and this is 100 ms rounded up to its next tick.
    shown: i64,
    /// What the lengthened frames of this pass have added so far.
    shift: i64,
    /// The frames of the first pass whose delay was lengthened.
    lengthened: u64,
    /// Whether this pass is the first.
    first_pass: bool,
}

impl ShownDelays {
    /// For a stream with `time_base` in seconds per tick.
    pub(crate) fn new(time_base: Rational, format: Format) -> Self {
        let (seconds, ticks) = (
            i64::from(time_base.numerator),
            i64::from(time_base.denominator),
        );
        // 100 ms lasts `ticks / (10 * seconds)` ticks of the stream; a time base that many times
        // finer holds it whole.
        let (shown_seconds, shown_parts) = (1, i64::from(SHOWN_FRAMES_PER_SECOND));
        let wanted = shown_seconds * ticks;
        let parts = shown_parts * seconds;
        let per_stored_tick = parts / greatest_common_divisor(wanted, parts);
        let finer = ticks
            .checked_mul(per_stored_tick)
            .filter(|&finer| i32::try_from(finer).is_ok());
        let (ticks, per_stored_tick) = finer.map_or((ticks, 1), |finer| (finer, per_stored_tick));
        // Rounded up; both numbers are above zero.
        let shown = (shown_seconds * ticks + shown_parts * seconds - 1) / (shown_parts * seconds);
        Self {
            format,
            seconds,
            ticks,
            per_stored_tick,
            shown,
            shift: 0,
            lengthened: 0,
            first_pass: true,
        }
    }

    /// The time base the clock reads, in seconds per tick.
    pub(crate) fn time_base(&self) -> Option<Rational> {
        Rational::new((
            i32::try_from(self.seconds).ok()?,
            i32::try_from(self.ticks).ok()?,
        ))
    }

    /// Whether a delay of `duration` ticks is one a browser shows for 100 ms. A delay of 0 or
    /// less is unknown.
    fn too_short(&self, duration: i64) -> bool {
        // `duration * seconds / ticks` against the limit, in whole numbers.
        let delay = i128::from(duration) * i128::from(self.seconds);
        let limit = |(limit_seconds, limit_parts): (i64, i64)| {
            (
                delay * i128::from(limit_parts),
                i128::from(limit_seconds) * i128::from(self.ticks),
            )
        };
        duration > 0
            && match self.format {
                Format::Image => {
                    let (delay, limit) = limit(IMAGE_LIMIT);
                    delay < limit
                }
                Format::AvifSequence => {
                    let (delay, limit) = limit(AVIF_SEQUENCE_LIMIT);
                    delay <= limit
                }
            }
    }

    /// The time of the next frame of the pass, in ticks of [`Self::time_base`], with its delay
    /// lengthened where a browser does.
    pub(crate) fn time(&mut self, stored: StoredTime) -> Result<StoredTime, TimestampProblem> {
        let scale = |time: i64| {
            time.checked_mul(self.per_stored_tick)
                .ok_or(TimestampProblem::OutOfRange)
        };
        let move_on = |time: Option<i64>| {
            time.map(|time| {
                scale(time)?
                    .checked_add(self.shift)
                    .ok_or(TimestampProblem::OutOfRange)
            })
            .transpose()
        };
        let duration = scale(stored.duration)?;
        let time = StoredTime {
            pts: move_on(stored.pts)?,
            best_effort: move_on(stored.best_effort)?,
            duration,
        };
        if !self.too_short(duration) {
            return Ok(time);
        }
        self.shift = self
            .shift
            .checked_add(self.shown - duration)
            .ok_or(TimestampProblem::OutOfRange)?;
        self.lengthened += u64::from(self.first_pass);
        Ok(StoredTime {
            duration: self.shown,
            ..time
        })
    }

    /// Starts the next pass, whose times FFmpeg gives from the start again.
    pub(crate) fn next_pass(&mut self) {
        self.shift = 0;
        self.first_pass = false;
    }

    /// The frames of the first pass whose delay was lengthened.
    pub(crate) fn lengthened(&self) -> u64 {
        self.lengthened
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delays(seconds: u32, ticks: u32, format: Format) -> ShownDelays {
        ShownDelays::new(
            Rational {
                numerator: seconds,
                denominator: ticks,
            },
            format,
        )
    }

    fn at(pts: i64, duration: i64) -> StoredTime {
        StoredTime {
            pts: Some(pts),
            best_effort: Some(pts),
            duration,
        }
    }

    #[test]
    fn a_gif_frame_of_10_ms_is_shown_for_100_ms_and_one_of_20_ms_as_it_is() {
        let mut gif = delays(1, 100, Format::Image);
        assert_eq!(gif.time(at(0, 1)), Ok(at(0, 10)));
        assert_eq!(gif.time(at(1, 2)), Ok(at(10, 2)));
        assert_eq!(gif.time(at(3, 10)), Ok(at(12, 10)));
        assert_eq!(gif.lengthened(), 1);
        assert_eq!(gif.time_base(), Rational::new((1, 100)));
    }

    #[test]
    fn an_image_delay_under_11_ms_is_lengthened_and_one_of_11_ms_is_not() {
        // APNG in ticks of 1/100,000 s.
        let mut apng = delays(1, 100_000, Format::Image);
        assert_eq!(apng.time(at(0, 1_099)), Ok(at(0, 10_000)));
        assert_eq!(apng.time(at(1_099, 1_100)), Ok(at(10_000, 1_100)));
        assert_eq!(apng.lengthened(), 1);
    }

    #[test]
    fn an_avif_delay_of_10_ms_is_lengthened_and_one_just_over_is_not() {
        let mut avif = delays(1, 100_000, Format::AvifSequence);
        assert_eq!(avif.time(at(0, 1_000)), Ok(at(0, 10_000)));
        assert_eq!(avif.time(at(1_000, 1_001)), Ok(at(10_000, 1_001)));
        assert_eq!(avif.lengthened(), 1);
    }

    #[test]
    fn a_time_base_without_100_ms_in_whole_ticks_gets_a_finer_one() {
        // The fuzz input's time base: 100 ms is 3,356,467.2 of its ticks.
        let mut avif = delays(1, 33_564_672, Format::AvifSequence);
        assert_eq!(avif.time_base(), Rational::new((1, 167_823_360)));
        assert_eq!(avif.time(at(0, 1_024)), Ok(at(0, 16_782_336)));
        assert_eq!(avif.time(at(1_024, 1_024)), Ok(at(16_782_336, 16_782_336)));
    }

    #[test]
    fn a_time_base_whose_finer_one_does_not_fit_32_bits_rounds_100_ms_up_to_its_next_tick() {
        // 100 ms is 100,000,000.7 ticks, and ten times as many ticks do not fit 32 bits.
        let mut avif = delays(1, 1_000_000_007, Format::AvifSequence);
        assert_eq!(avif.time_base(), Rational::new((1, 1_000_000_007)));
        assert_eq!(avif.time(at(0, 20_000_000)), Ok(at(0, 20_000_000)));
        assert_eq!(
            avif.time(at(20_000_000, 10_000_000)),
            Ok(at(20_000_000, 100_000_001))
        );
        assert_eq!(
            avif.time(at(30_000_000, 20_000_000)),
            Ok(at(120_000_001, 20_000_000))
        );
    }

    #[test]
    fn a_later_pass_starts_again_and_counts_nothing() {
        let mut gif = delays(1, 100, Format::Image);
        assert_eq!(gif.time(at(0, 1)), Ok(at(0, 10)));
        assert_eq!(gif.time(at(1, 1)), Ok(at(10, 10)));
        gif.next_pass();
        assert_eq!(gif.time(at(0, 1)), Ok(at(0, 10)));
        assert_eq!(gif.time(at(1, 1)), Ok(at(10, 10)));
        assert_eq!(gif.lengthened(), 2);
    }

    #[test]
    fn an_unknown_delay_stays_unknown() {
        let mut gif = delays(1, 100, Format::Image);
        assert_eq!(gif.time(at(0, 0)), Ok(at(0, 0)));
        assert_eq!(gif.lengthened(), 0);
    }
}
