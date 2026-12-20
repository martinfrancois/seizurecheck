//! Without display order a B picture takes a reference picture's time.
//! See `docs/adr/0426-mpeg-program-streams-time-pictures-in-display-order.md`.

use super::{MpegPresentation, Packet, Rational, UNVERIFIED_PES_TIME, pes};
use crate::mpeg_video::{CodingType, PictureOrder};
use crate::picture_metadata::{FieldCondition, Unproved};

const NO_START: &str = "the first picture of the MPEG program stream has no PES time";
const NO_PACKET_TIME: &str = "a picture starts in a new video packet without a PES time";
const RATE_CHANGE: &str = "the MPEG-2 sequence headers change the frame rate";
const DISAGREEMENT: &str = "a PES time disagrees with the MPEG-2 sequence rate and picture order";
const OUT_OF_RANGE: &str = "a picture time is outside the MPEG program clock";
const REFERENCE_OUT_OF_ORDER: &str =
    "a reference picture is out of display order in the MPEG program stream";
/// The clock counts frames. Each of two field pictures can begin a packet of its own with a
/// time of its own, which the clock cannot check against one time for the frame.
const FIELD_PICTURES: &str =
    "the field model does not read MPEG-2 frames coded as two field pictures in a program stream";

/// Each group numbers its pictures in display order even when a reference
/// picture precedes the B pictures that depend on it in the file.
#[derive(Default)]
pub(super) struct ProgramClock {
    headers: Option<pes::ProgramHeaders>,
    /// The earliest rejected picture in display order, including a waiting I or P picture.
    stop: Option<(u64, FieldCondition, &'static str)>,
    start: Option<i64>,
    ticks: i64,
    sent: i64,
    group_start: i64,
    held_reference: Option<u64>,
}

impl ProgramClock {
    pub(super) fn new(headers: Option<pes::ProgramHeaders>) -> Self {
        Self {
            headers,
            ..Self::default()
        }
    }

    pub(super) fn refusal_at(&self, index: u64) -> Option<Unproved> {
        let (stop, condition, reason) = self.stop?;
        (index >= stop).then(|| Unproved::new(condition, reason))
    }

    /// Stops the field pass at `index` unless a picture shown earlier stopped it already.
    fn stop_at(&mut self, index: u64, condition: FieldCondition, reason: &'static str) {
        if self.stop.is_none_or(|(stop, _, _)| index < stop) {
            self.stop = Some((index, condition, reason));
        }
    }

    /// Where the decoder shows a picture the clock cannot place: a B picture at once, in place
    /// of nothing it holds, and an I or P picture no earlier than after the reference picture it
    /// releases. A picture of unknown type is taken for a B picture.
    fn unplaced(&self, coding_type: Option<CodingType>) -> u64 {
        let sent = u64::try_from(self.sent).unwrap_or(u64::MAX);
        match coding_type {
            Some(CodingType::Intra | CodingType::Predicted) => sent,
            Some(CodingType::Bidirectional) | None => sent.saturating_sub(1),
        }
    }

    fn packet_time(
        &mut self,
        packet: &mut Packet,
        reference: u16,
    ) -> Result<Option<i64>, &'static str> {
        if packet.position() < 0 {
            // Only another picture sharing an already timed packet needs no time of its own.
            return if packet.pts().is_none() {
                Ok(None)
            } else {
                Err(UNVERIFIED_PES_TIME)
            };
        }
        let stored = self
            .headers
            .as_mut()
            .and_then(|headers| headers.time(packet.position(), reference));
        match stored {
            Some(pes::Time::Stated(time)) if packet.pts() == Some(time) => Ok(Some(time)),
            Some(pes::Time::OfAnotherPicture) => {
                // The picture shares the packet of the picture that owns its time. The decoder
                // would show it at that picture's time.
                packet.set_pts(None);
                packet.set_dts(None);
                Ok(None)
            }
            Some(pes::Time::Missing) if self.sent == 0 => Err(NO_START),
            Some(pes::Time::Missing) => Err(NO_PACKET_TIME),
            _ => Err(UNVERIFIED_PES_TIME),
        }
    }

    /// The time of a picture whose headers the field model reads, or `None` when the clock
    /// cannot place it. The clock then stops at the place the decoder shows it.
    pub(super) fn packet(
        &mut self,
        header: MpegPresentation,
        packet: &mut Packet,
        base: Option<Rational>,
    ) -> Option<i64> {
        let pts = self.packet_time(packet, header.reference);
        self.picture(header, pts, base)
    }

    /// Stops the clock at the place of a picture whose headers the field model cannot read, so
    /// that the pictures shown before it keep their fields.
    pub(super) fn unread(&mut self, order: Option<PictureOrder>, reason: &'static str) {
        let index = order
            .and_then(|order| self.place(order).ok())
            .unwrap_or_else(|| self.unplaced(order.map(|order| order.coding_type)));
        self.stop_at(index, FieldCondition::ReadFormat, reason);
        self.sent = self.sent.saturating_add(1);
    }

    pub(super) fn time_of(&self, index: u64) -> Option<i64> {
        self.start?
            .checked_add(self.ticks.checked_mul(i64::try_from(index).ok()?)?)
    }

    fn picture(
        &mut self,
        header: MpegPresentation,
        pts: Result<Option<i64>, &'static str>,
        base: Option<Rational>,
    ) -> Option<i64> {
        let timed = self.timed(header, pts, base);
        if let Err(reason) = timed {
            let index = self.unplaced(Some(header.coding_type));
            self.stop_at(index, FieldCondition::ExactTiming, reason);
        }
        self.sent = self.sent.saturating_add(1);
        timed.ok()
    }

    fn timed(
        &mut self,
        header: MpegPresentation,
        pts: Result<Option<i64>, &'static str>,
        base: Option<Rational>,
    ) -> Result<i64, &'static str> {
        let ticks = period_ticks(header.period, base);
        if self.sent == 0 {
            self.start = Some(pts?.ok_or(NO_START)?);
            if header.reference != 0 {
                return Err("the first picture of the program stream is not first in its group");
            }
            self.ticks = ticks?;
        }
        let index = self.place(header.order())?;
        let time = self.time_of(index).ok_or(OUT_OF_RANGE)?;
        if header.field_pictures {
            self.stop_at(index, FieldCondition::ReadFormat, FIELD_PICTURES);
        }
        // The derived time identifies the picture even when its PES time is wrong.
        // Let the decoder return earlier pictures before stopping at this one.
        let problem = match (ticks, pts) {
            (Err(reason), _) | (_, Err(reason)) => Some(reason),
            (Ok(period), _) if period != self.ticks => Some(RATE_CHANGE),
            (_, Ok(Some(stored))) if stored != time => Some(DISAGREEMENT),
            _ => None,
        };
        if let Some(reason) = problem {
            self.stop_at(index, FieldCondition::ExactTiming, reason);
        }
        Ok(time)
    }

    /// Where a picture is shown, from its temporal reference and the pictures sent before it.
    fn place(&mut self, order: PictureOrder) -> Result<u64, &'static str> {
        if let Some(group) = order.group {
            if group.broken_link {
                return Err("a group of pictures in the program stream marks a broken link");
            }
            self.group_start = self.sent;
        }
        // temporal_reference wraps every 1,024 pictures. Choose the nearest
        // cycle, within the same bound as the pending picture queue.
        let expected = (self.sent - self.group_start) % 1024;
        let delta = (i64::from(order.reference) - expected + 512).rem_euclid(1024) - 512;
        if delta.unsigned_abs() >= 16 {
            return Err("a picture is more than 15 places from its place in display order");
        }
        let index = self
            .sent
            .checked_add(delta)
            .and_then(|n| u64::try_from(n).ok())
            .ok_or(OUT_OF_RANGE)?;
        self.check_order(order.coding_type, index)?;
        Ok(index)
    }

    // A B picture is displayed immediately. Each I or P picture releases the
    // previous reference picture and waits for the intervening B pictures.
    fn check_order(&mut self, coding: CodingType, index: u64) -> Result<(), &'static str> {
        let next = u64::try_from(self.sent)
            .map_err(|_| OUT_OF_RANGE)?
            .checked_sub(1);
        if coding == CodingType::Bidirectional {
            if next != Some(index) || self.held_reference.is_none_or(|held| held <= index) {
                return Err("a B picture is out of display order in the MPEG program stream");
            }
        } else {
            self.release(next)?;
            if next.is_some_and(|shown| index <= shown) {
                return Err(REFERENCE_OUT_OF_ORDER);
            }
            self.held_reference = Some(index);
        }
        Ok(())
    }

    /// Checks the reference picture the decoder shows at `next`, when an I or P picture or the
    /// end of the stream releases it.
    fn release(&mut self, next: Option<u64>) -> Result<(), &'static str> {
        if self.held_reference == next {
            return Ok(());
        }
        // The decoder shows the reference picture it holds at the place the clock gave another
        // picture.
        if let Some(shown) = next {
            self.stop_at(shown, FieldCondition::ExactTiming, REFERENCE_OUT_OF_ORDER);
        }
        Err(REFERENCE_OUT_OF_ORDER)
    }

    /// The stream ends, and the decoder shows the reference picture it holds.
    pub(super) fn end(&mut self) {
        let next = u64::try_from(self.sent).unwrap_or(u64::MAX).checked_sub(1);
        // The refusal is recorded at the place of the picture.
        self.release(next).ok();
    }
}

fn period_ticks(period: Rational, base: Option<Rational>) -> Result<i64, &'static str> {
    let base = base.ok_or("the program stream has no time base")?;
    let numerator = u64::from(period.numerator) * u64::from(base.denominator);
    let denominator = u64::from(period.denominator) * u64::from(base.numerator);
    if denominator == 0 || numerator == 0 || numerator % denominator != 0 {
        return Err("the sequence period is not a whole number of ticks of the program clock");
    }
    i64::try_from(numerator / denominator).map_err(|_| OUT_OF_RANGE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mpeg_video::CodingType::{self, Bidirectional, Intra, Predicted};
    use crate::mpeg_video::GroupHeader;

    const BASE: Option<Rational> = Some(Rational {
        numerator: 1,
        denominator: 90_000,
    });

    /// Why the clock refuses the picture shown at `index`.
    fn stopped(clock: &ProgramClock, index: u64) -> Option<&'static str> {
        clock
            .stop
            .filter(|(stop, _, _)| index >= *stop)
            .map(|(_, _, reason)| reason)
    }

    fn picture(coding_type: CodingType, reference: u16) -> MpegPresentation {
        MpegPresentation {
            coding_type,
            reference,
            ..super::super::tests::mpeg_test_declaration()
        }
    }

    #[test]
    fn a_b_picture_cannot_take_the_reference_pictures_time() {
        let mut clock = ProgramClock::default();
        assert_eq!(
            clock.picture(picture(Intra, 0), Ok(Some(48_600)), BASE),
            Some(48_600)
        );
        assert_eq!(
            clock.picture(picture(Predicted, 1), Ok(None), BASE),
            Some(52_200)
        );
        assert!(
            clock
                .picture(picture(Bidirectional, 3), Ok(None), BASE)
                .is_none()
        );
        // The decoder shows the B picture at once, before P1, and so in place of no picture
        // the clock has timed.
        assert_eq!(stopped(&clock, 0), None);
        assert_eq!(
            stopped(&clock, 1),
            Some("a B picture is out of display order in the MPEG program stream")
        );
    }

    #[test]
    fn an_unread_reference_picture_stops_the_clock_at_its_place() {
        let mut clock = ProgramClock::default();
        clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
        clock
            .picture(picture(Predicted, 2), Ok(None), BASE)
            .unwrap();
        clock
            .picture(picture(Bidirectional, 1), Ok(None), BASE)
            .unwrap();
        let order = PictureOrder {
            coding_type: Predicted,
            reference: 4,
            group: None,
        };
        clock.unread(Some(order), "unread");
        // B3 comes after P4 in the file and is shown before it.
        assert_eq!(
            clock.picture(picture(Bidirectional, 3), Ok(None), BASE),
            Some(10_800)
        );
        for index in 0..4 {
            assert_eq!(stopped(&clock, index), None);
        }
        assert_eq!(
            clock.refusal_at(4),
            Some(Unproved::new(FieldCondition::ReadFormat, "unread"))
        );
    }

    #[test]
    fn the_next_reference_picture_cannot_skip_a_b_picture() {
        let mut clock = ProgramClock::default();
        clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
        clock
            .picture(picture(Predicted, 3), Ok(None), BASE)
            .unwrap();
        clock
            .picture(picture(Bidirectional, 1), Ok(None), BASE)
            .unwrap();
        assert!(
            clock
                .picture(picture(Predicted, 4), Ok(None), BASE)
                .is_none()
        );
        // P4 releases P3 at index 2, the place the clock gave the missing B2.
        assert_eq!(stopped(&clock, 1), None);
        assert_eq!(stopped(&clock, 2), Some(REFERENCE_OUT_OF_ORDER));
    }

    #[test]
    fn the_end_of_the_stream_releases_a_displaced_reference_picture() {
        let mut clock = ProgramClock::default();
        clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
        clock
            .picture(picture(Predicted, 3), Ok(None), BASE)
            .unwrap();
        clock
            .picture(picture(Bidirectional, 1), Ok(None), BASE)
            .unwrap();
        clock.end();
        assert_eq!(stopped(&clock, 1), None);
        assert_eq!(stopped(&clock, 2), Some(REFERENCE_OUT_OF_ORDER));
        let mut whole = ProgramClock::default();
        whole.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
        whole.end();
        assert_eq!(stopped(&whole, 0), None);
    }

    #[test]
    fn an_unverified_reference_stops_only_after_the_intervening_b_pictures() {
        for bad_time in [
            Err(NO_PACKET_TIME),
            Err(UNVERIFIED_PES_TIME),
            Ok(Some(10_801)),
        ] {
            let mut clock = ProgramClock::default();
            clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
            // P3 releases I0. Both B pictures are shown before the bad P3.
            assert_eq!(
                clock.picture(picture(Predicted, 3), bad_time, BASE),
                Some(10_800)
            );
            for index in [1, 2] {
                clock
                    .picture(picture(Bidirectional, index), Ok(None), BASE)
                    .unwrap();
            }
            for index in 0..3 {
                assert_eq!(stopped(&clock, index), None);
            }
            assert_eq!(
                stopped(&clock, 3),
                Some(bad_time.err().unwrap_or(DISAGREEMENT))
            );
        }
    }

    #[test]
    fn a_change_of_rate_leaves_the_preceding_reference_available() {
        let mut clock = ProgramClock::default();
        clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
        let mut changed = picture(Predicted, 1);
        changed.period.denominator = 30;
        clock.picture(changed, Ok(None), BASE).unwrap();
        assert_eq!(stopped(&clock, 0), None);
        assert_eq!(stopped(&clock, 1), Some(RATE_CHANGE));
    }

    #[test]
    fn a_b_picture_after_a_frame_of_field_pictures_keeps_its_fields() {
        // I0 P2 B1 I4 B3 in the file. I4 is coded as two field pictures, and B3 starts in the
        // PES packet that the second field of I4 starts, with or without a time of its own.
        for stated in [true, false] {
            let mut bytes = vec![0, 0, 1, 0xe0, 0, 0, 0x80, 0, 0];
            if stated {
                bytes.splice(7..9, [0x80, 5, 0x21, 0, 1, 0x7e, 0x91]);
            }
            bytes.extend([0, 0, 1, 0, 0x01, 0x0f, 0xff, 0, 0, 1, 0, 0x00, 0xdf]);
            let length = u16::try_from(bytes.len() - 6).unwrap().to_be_bytes();
            bytes[4..6].copy_from_slice(&length);
            let path = std::env::temp_dir().join(format!(
                "seizurecheck-program-clock-{}-{stated}.mpg",
                std::process::id()
            ));
            std::fs::write(&path, &bytes).unwrap();
            let file = std::fs::File::open(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            let mut clock = ProgramClock::new(Some(pes::ProgramHeaders::of_file(file, 0x1e0)));
            clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
            clock
                .picture(picture(Predicted, 2), Ok(None), BASE)
                .unwrap();
            clock
                .picture(picture(Bidirectional, 1), Ok(None), BASE)
                .unwrap();
            let fields = MpegPresentation {
                field_pictures: true,
                ..picture(Intra, 4)
            };
            clock.picture(fields, Ok(None), BASE).unwrap();
            let mut packet = Packet::empty();
            packet.set_position(0);
            packet.set_pts(stated.then_some(16_200));
            assert_eq!(
                clock.packet(picture(Bidirectional, 3), &mut packet, BASE),
                Some(10_800)
            );
            // FFmpeg must not show B3 at the time of the field it shares a packet with.
            assert_eq!(packet.pts(), None);
            for index in 0..4 {
                assert_eq!(stopped(&clock, index), None, "stated {stated}");
            }
            assert_eq!(stopped(&clock, 4), Some(FIELD_PICTURES));
        }
    }

    #[test]
    fn the_first_bad_time_in_display_order_wins() {
        let mut clock = ProgramClock::default();
        clock.picture(picture(Intra, 0), Ok(Some(0)), BASE).unwrap();
        clock
            .picture(picture(Predicted, 3), Err(UNVERIFIED_PES_TIME), BASE)
            .unwrap();
        clock
            .picture(picture(Bidirectional, 1), Ok(Some(3_599)), BASE)
            .unwrap();
        assert_eq!(stopped(&clock, 1), Some(DISAGREEMENT));
    }

    #[test]
    fn broken_links_fractional_ticks_and_time_overflow_stop_the_clock() {
        let mut header = picture(Intra, 0);
        let mut clock = ProgramClock::default();
        let coarse = Some(Rational {
            numerator: 1,
            denominator: 24,
        });
        assert!(clock.picture(header, Ok(Some(0)), coarse).is_none());
        header.group = Some(GroupHeader {
            drop_frame: false,
            hours: 0,
            minutes: 0,
            seconds: 0,
            pictures: 0,
            closed: false,
            broken_link: true,
        });
        assert!(clock.picture(header, Ok(Some(0)), BASE).is_none());
        let mut clock = ProgramClock::default();
        clock
            .picture(picture(Intra, 0), Ok(Some(i64::MAX)), BASE)
            .unwrap();
        assert!(
            clock
                .picture(picture(Predicted, 1), Ok(None), BASE)
                .is_none()
        );
    }
}
