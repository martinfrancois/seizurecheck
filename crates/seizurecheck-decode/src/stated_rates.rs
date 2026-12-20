//! Follows whether every header of an elementary stream that FFmpeg times by the frame rate
//! states one: the sequence parameter sets of H.264, the video and sequence parameter sets of
//! HEVC, and the sequence headers of AV1.
//!
//! Such a stream stores no frame times. FFmpeg's parser takes the rate of each frame from the
//! header the frame uses, and keeps the rate it had where that header states none; before any
//! header stated one, the frames are 1/25 s apart (`compute_frame_duration` in
//! `libavformat/demux.c`). So one header without a rate gives some frames times that nothing in
//! the stream states. Why:
//! `docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.

use std::fmt;

use crate::colour_descriptions::Headers;
use crate::error::PUT_IT_IN_A_CONTAINER;
use crate::h264::Bits;
use crate::info::Rational;

/// A header of an elementary stream that states no frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unstated {
    codec: &'static str,
    headers: Headers,
}

impl fmt::Display for Unstated {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "a {} of the {} stream states no frame rate, and the stream stores no frame times, \
             so nothing says when the frames of that {} are shown. {PUT_IT_IN_A_CONTAINER}",
            self.headers.one, self.codec, self.headers.short
        )
    }
}

/// Whether a header of one stream stated no frame rate.
#[derive(Debug)]
pub(crate) struct StatedRates {
    codec: &'static str,
    headers: Headers,
    unstated: bool,
}

impl StatedRates {
    pub(crate) fn new(codec: &'static str, headers: Headers) -> Self {
        Self {
            codec,
            headers,
            unstated: false,
        }
    }

    /// Takes whether a header states a frame rate. A header seizurecheck cannot read as far as its
    /// rate states none, as what it states is not known.
    pub(crate) fn take(&mut self, states_a_rate: bool) {
        self.unstated |= !states_a_rate;
    }

    /// An error once a header stated no frame rate, from then on.
    pub(crate) fn check(&self) -> Result<(), Unstated> {
        if self.unstated {
            Err(Unstated {
                codec: self.codec,
                headers: self.headers,
            })
        } else {
            Ok(())
        }
    }
}

/// The tick and the time scale of a timing information: `num_units_in_tick` and `time_scale` of
/// H.264 and HEVC, `num_units_in_display_tick` and `time_scale` of AV1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ticks {
    units_in_tick: u32,
    time_scale: u32,
}

impl Ticks {
    /// Reads the two fields, 32 bits each. `None` when they are cut short.
    pub(crate) fn read(bits: &mut Bits) -> Option<Self> {
        Some(Self {
            units_in_tick: bits.take(32)?,
            time_scale: bits.take(32)?,
        })
    }

    /// Whether FFmpeg's H.264 parser takes a rate from them: it doubles the tick in 32 bits
    /// (`h264_parser.c`), and the decoder refuses a tick or a time scale of 0 (`h264_ps.c`).
    pub(crate) fn state_an_h264_rate(self) -> bool {
        (1..1 << 31).contains(&self.units_in_tick) && self.time_scale > 0
    }

    /// An H.264 frame of two fields lasts two VUI ticks. The transport
    /// stream's picture times must independently confirm this interval.
    pub(crate) fn h264_frame_period(self) -> Option<Rational> {
        if !self.state_an_h264_rate() {
            return None;
        }
        let duration = self.units_in_tick * 2;
        let divisor = u32::try_from(greatest_common_divisor(
            u64::from(duration),
            u64::from(self.time_scale),
        ))
        .ok()?;
        Some(Rational {
            numerator: duration / divisor,
            denominator: self.time_scale / divisor,
        })
    }

    /// Whether FFmpeg's HEVC parser takes a rate from them: it holds both in signed 32-bit
    /// numbers and takes none unless both are above 0 (`hevc/parser.c`).
    pub(crate) fn state_an_hevc_rate(self) -> bool {
        let signed_positive = |value: u32| i32::try_from(value).is_ok_and(|value| value > 0);
        signed_positive(self.units_in_tick) && signed_positive(self.time_scale)
    }

    /// Whether FFmpeg's AV1 parser takes a rate from them and `num_ticks_per_picture_minus_1`:
    /// FFmpeg's reader refuses the largest number of the code, and `ff_av1_framerate` in
    /// `libavcodec/av1_parse.c` gives none for a 0 or for a reduced fraction that does not fit in
    /// signed 32 bits.
    pub(crate) fn state_an_av1_rate(self, ticks_per_picture_minus_one: u32) -> bool {
        if ticks_per_picture_minus_one == u32::MAX || self.time_scale == 0 {
            return false;
        }
        let ticks_per_picture = u64::from(ticks_per_picture_minus_one) + 1;
        let duration = u64::from(self.units_in_tick) * ticks_per_picture;
        let scale = u64::from(self.time_scale);
        let divisor = greatest_common_divisor(duration, scale);
        let fits = |value: u64| i32::try_from(value).is_ok();
        duration > 0
            && i64::try_from(duration).is_ok()
            && fits(duration / divisor)
            && fits(scale / divisor)
    }
}

/// The timing information of an H.264 or HEVC header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimingInformation {
    Absent,
    Present(Ticks),
}

impl TimingInformation {
    /// Reads `timing_info_present_flag` of H.264 or `vui_timing_info_present_flag` of HEVC and
    /// the tick and the time scale after it. `None` when they are cut short.
    pub(crate) fn read(bits: &mut Bits) -> Option<Self> {
        if bits.take(1)? == 0 {
            return Some(Self::Absent);
        }
        Ticks::read(bits).map(Self::Present)
    }

    /// Whether it states a rate by `states_a_rate`, the rule of one codec's parser.
    pub(crate) fn states_a_rate(self, states_a_rate: fn(Ticks) -> bool) -> bool {
        match self {
            Self::Absent => false,
            Self::Present(ticks) => states_a_rate(ticks),
        }
    }
}

fn greatest_common_divisor(mut first: u64, mut second: u64) -> u64 {
    while second != 0 {
        (first, second) = (second, first % second);
    }
    first.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour_descriptions::SEQUENCE_PARAMETER_SETS;

    #[test]
    fn one_header_without_a_rate_is_refused_from_then_on() {
        let mut rates = StatedRates::new("H.264", SEQUENCE_PARAMETER_SETS);
        rates.take(true);
        assert_eq!(rates.check(), Ok(()));
        rates.take(false);
        rates.take(true);
        let message = rates.check().err().map(|unstated| unstated.to_string());
        assert_eq!(
            message.as_deref(),
            Some(
                "a sequence parameter set of the H.264 stream states no frame rate, and the \
                 stream stores no frame times, so nothing says when the frames of that set are \
                 shown. Put the stream in a container that stores the times, at the rate it was \
                 made at, and check that file: for example `mkvmerge -o checked.mkv \
                 --default-duration 0:30fps <stream>` for 30 frames per second"
            )
        );
    }

    #[test]
    fn an_h264_frame_lasts_two_ticks() {
        let period = |units_in_tick, time_scale| {
            Ticks {
                units_in_tick,
                time_scale,
            }
            .h264_frame_period()
        };
        assert_eq!(period(1, 50), Rational::new((1, 25)));
        assert_eq!(period(1001, 60_000), Rational::new((1001, 30_000)));
        assert_eq!(period(0, 50), None);
        assert_eq!(period(1, 0), None);
        assert_eq!(period(1 << 31, 50), None);
    }

    #[test]
    fn the_ticks_state_a_rate_where_ffmpegs_parser_takes_one() {
        let ticks = |units_in_tick, time_scale| Ticks {
            units_in_tick,
            time_scale,
        };
        assert!(ticks(1, 60).state_an_h264_rate());
        assert!(!ticks(0, 60).state_an_h264_rate());
        assert!(!ticks(1, 0).state_an_h264_rate());
        // Doubled in 32 bits, the tick would wrap.
        assert!(!ticks(1 << 31, 60).state_an_h264_rate());
        assert!(ticks(1, 50).state_an_hevc_rate());
        assert!(!ticks(0, 50).state_an_hevc_rate());
        // 30 frames per second, but beyond a signed 32-bit number.
        assert!(!ticks(100_000_000, 3_000_000_000).state_an_hevc_rate());
        assert!(ticks(1, 30).state_an_av1_rate(0));
        assert!(ticks(1001, 30_000).state_an_av1_rate(0));
        assert!(!ticks(0, 30).state_an_av1_rate(0));
        assert!(!ticks(1, 30).state_an_av1_rate(u32::MAX));
        // The reduced fraction 3,000,000,001/30 does not fit in signed 32 bits.
        assert!(!ticks(3_000_000_001, 30).state_an_av1_rate(0));
    }
}
