//! Checks that FFmpeg's MPEG-1 and MPEG-2 video decoder found every start code seizurecheck read.
//!
//! seizurecheck takes every `00 00 01` on a byte boundary for a start code, as the standards do: no
//! other part of a stream may hold those bytes. Unpatched FFmpeg looks for the next start code only after
//! the bytes its slice decoder used, and that decoder reads through what the standards forbid,
//! such as a coefficient escape with the level 0, whose zero bits can form a start code. A
//! stream can so hold a start code that seizurecheck reads as the start of a slice and FFmpeg as
//! coefficients. FFmpeg then shows another picture than a decoder that follows the standards,
//! and it reports no error. Strict coefficient validation rejects that zero-escape example
//! before this comparison; the comparison remains for other start-code mismatches.
//!
//! With `startcode` in its `debug` option, FFmpeg logs every start code it finds in a packet
//! (`decode_chunks` in `libavcodec/mpeg12dec.c`). seizurecheck compares them with the ones it read
//! in the packet it sent and refuses the stream when they differ. Why:
//! `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.
//!
//! The check needs a decoder that decodes each slice before it looks for the next start code,
//! and each packet before it returns a picture. FFmpeg's does so unless it runs threads, and
//! seizurecheck decodes on one thread (`docs/adr/0200-the-decoder-runs-on-one-thread.md`). So the
//! start codes of every packet sent are compared before the next picture is handed on.

use std::collections::VecDeque;
use std::ffi::CStr;

use crate::mpeg_video::{START_CODE_PREFIX, find_start_code};

/// The option that makes FFmpeg's decoder log the start codes it finds, and its value.
pub(crate) const DEBUG_OPTION: (&str, &str) = ("debug", "startcode");

/// The format of the line FFmpeg logs for a start code, as `decode_chunks` passes it to the log:
/// the code with its prefix as one number, how many bytes of the packet end with it, and how
/// many follow.
pub(crate) const LOG_FORMAT: &CStr = c"%3X at %td left %d\n";

/// What a start code prefix `00 00 01` adds to the code in the number FFmpeg logs.
const PREFIX_VALUE: u32 = 0x100;

/// The largest number FFmpeg takes for a start code, the prefix with the code `FF`. At the end
/// of a packet it takes the last four bytes as one number, so that `00 00 00` and any byte count
/// as a start code too (`avpriv_find_start_code` in `libavcodec/utils.c`, `decode_chunks`).
const HIGHEST_VALUE: u32 = PREFIX_VALUE + 0xFF;

/// What FFmpeg takes for a start code in a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StartCode {
    /// The four bytes as one number: [`PREFIX_VALUE`] and the code, or less than
    /// [`PREFIX_VALUE`] for `00 00 00` and a byte at the end of a packet.
    value: u32,
    /// How many bytes of the packet end with it.
    end: usize,
    /// How many bytes of the packet follow it.
    left: usize,
}

impl StartCode {
    /// The start code a line of FFmpeg's log names, or `None` when the line is not one that
    /// [`LOG_FORMAT`] writes.
    pub(crate) fn logged(line: &str) -> Option<Self> {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        let [code, "at", end, "left", left] = words[..] else {
            return None;
        };
        let value = u32::from_str_radix(code, 16).ok()?;
        (value <= HIGHEST_VALUE).then_some(Self {
            value,
            end: end.parse().ok()?,
            left: left.parse().ok()?,
        })
    }

    /// Whether this start code stands after `other` in a packet of the same length.
    fn follows(&self, other: &Self) -> bool {
        self.end > other.end && self.end + self.left == other.end + other.left
    }
}

/// The start codes of a packet, found as FFmpeg and seizurecheck's parser find them: the search for
/// the next one goes on after the code. Where no start code is left and four or more bytes
/// are, FFmpeg takes the last four for a start code when they are `00 00 00` and any byte, as
/// zero stuffing at the end of a packet is. It does nothing with such a number but log it.
pub(crate) fn start_codes(data: &[u8]) -> Vec<StartCode> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(prefix) = find_start_code(&data[from..]) {
        let Some(&code) = data.get(from + prefix + START_CODE_PREFIX.len()) else {
            break;
        };
        from += prefix + START_CODE_PREFIX.len() + 1;
        found.push(StartCode {
            value: PREFIX_VALUE + u32::from(code),
            end: from,
            left: data.len() - from,
        });
    }
    let at_the_end = data[from..]
        .last_chunk()
        .map(|&last| u32::from_be_bytes(last));
    if let Some(value) = at_the_end.filter(|&value| value < PREFIX_VALUE) {
        found.push(StartCode {
            value,
            end: data.len(),
            left: 0,
        });
    }
    found
}

/// The start codes FFmpeg's decoder logged since they were last taken, in the order logged.
///
/// The decoder has one context, reads one packet at a time and logs its start codes in their
/// order. A start code that does not stand after the one logged before it, in a packet of the
/// same length, starts another packet.
#[derive(Debug, Default)]
pub(crate) struct Logged {
    start_codes: Vec<StartCode>,
}

impl Logged {
    /// Takes in a start code the decoder logged.
    pub(crate) fn log(&mut self, start_code: StartCode) {
        self.start_codes.push(start_code);
    }

    /// Removes and returns the start codes logged, packet by packet. The decoder reads a packet
    /// to its end before it returns to its caller, so between two calls of FFmpeg every packet
    /// logged is whole.
    pub(crate) fn take(&mut self) -> Vec<Vec<StartCode>> {
        let mut packets: Vec<Vec<StartCode>> = Vec::new();
        for start_code in self.start_codes.drain(..) {
            match packets.last_mut() {
                Some(packet) if packet.last().is_some_and(|last| start_code.follows(last)) => {
                    packet.push(start_code);
                }
                _ => packets.push(vec![start_code]),
            }
        }
        packets
    }
}

/// A packet seizurecheck gave FFmpeg whose start codes FFmpeg has not logged.
#[derive(Debug)]
struct Waiting {
    start_codes: Vec<StartCode>,
    /// The packet's byte offset in the file, when the container knows it.
    byte: Option<u64>,
}

/// FFmpeg did not log the start codes seizurecheck read in a packet. Holds the packet's byte offset
/// in the file, when the container knows it and the packet is one seizurecheck sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NotFound(pub(crate) Option<u64>);

/// The start codes seizurecheck read in what it gave FFmpeg, until FFmpeg has logged the same.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    /// The start codes of the decoder configuration. FFmpeg reads it before the first packet,
    /// so they may be logged without a packet, or before those of a packet.
    configuration: Vec<StartCode>,
    /// The packets sent and not yet found in the log, in the order sent.
    waiting: VecDeque<Waiting>,
}

impl Sent {
    /// For a decoder that is opened with `configuration`.
    pub(crate) fn opened_with(configuration: &[u8]) -> Self {
        Self {
            configuration: start_codes(configuration),
            waiting: VecDeque::new(),
        }
    }

    /// Takes in a packet right before it goes to FFmpeg, with its byte offset in the file. A
    /// packet in which seizurecheck read no start code has none that FFmpeg could read as
    /// something else, and FFmpeg logs nothing for it.
    pub(crate) fn send(&mut self, data: &[u8], byte: Option<u64>) {
        let start_codes = start_codes(data);
        if !start_codes.is_empty() {
            self.waiting.push_back(Waiting { start_codes, byte });
        }
    }

    /// Takes in the start codes FFmpeg logged for one packet. FFmpeg reads the packets in the
    /// order sent, so they must be those of the oldest packet not found yet, or those of the
    /// decoder configuration.
    ///
    /// [`Logged`] cannot tell the configuration from a packet of the same length whose first
    /// start code stands further in, and hands the two on as one packet. So the start codes of
    /// the configuration may also stand before those of the oldest packet.
    pub(crate) fn found(&mut self, logged: &[StartCode]) -> Result<(), NotFound> {
        let oldest = self.waiting.front();
        let after_the_configuration = logged.strip_prefix(self.configuration.as_slice());
        let of_the_oldest = oldest.is_some_and(|oldest| {
            oldest.start_codes == logged
                || after_the_configuration == Some(oldest.start_codes.as_slice())
        });
        if of_the_oldest {
            self.waiting.pop_front();
            Ok(())
        } else if logged == self.configuration {
            Ok(())
        } else {
            Err(NotFound(oldest.and_then(|oldest| oldest.byte)))
        }
    }

    /// Fails when FFmpeg has not logged the start codes of every packet sent.
    pub(crate) fn all_found(&self) -> Result<(), NotFound> {
        match self.waiting.front() {
            Some(oldest) => Err(NotFound(oldest.byte)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sequence header, a picture header and two slices, with the bytes each holds after its
    /// start code.
    const PACKET: [u8; 22] = [
        0, 0, 1, 0xB3, 9, 9, 0, 0, 1, 0x00, 9, 0, 0, 1, 0x01, 9, 9, 9, 0, 0, 1, 0x02,
    ];

    fn start_code(value: u32, end: usize, left: usize) -> StartCode {
        StartCode { value, end, left }
    }

    #[test]
    fn the_start_codes_of_a_packet_are_found_with_their_places() {
        assert_eq!(
            start_codes(&PACKET),
            [
                start_code(0x1B3, 4, 18),
                start_code(0x100, 10, 12),
                start_code(0x101, 15, 7),
                start_code(0x102, 22, 0),
            ]
        );
        // Zero bytes before the first, and a prefix cut off at the end.
        assert_eq!(
            start_codes(&[0, 0, 0, 0, 1, 0xB8, 7, 0, 0, 1]),
            [start_code(0x1B8, 6, 4)]
        );
        assert_eq!(start_codes(&[]), []);
    }

    #[test]
    fn three_zero_bytes_and_any_byte_at_the_end_of_a_packet_count_as_ffmpeg_counts_them() {
        // Zero stuffing after the last slice: FFmpeg logs the last four bytes as the number 0.
        assert_eq!(
            start_codes(&[0, 0, 1, 0x01, 9, 0, 0, 0, 0, 0]),
            [start_code(0x101, 4, 6), start_code(0, 10, 0)]
        );
        assert_eq!(
            start_codes(&[0, 0, 1, 0x01, 9, 0, 0, 0, 7]),
            [start_code(0x101, 4, 5), start_code(7, 9, 0)]
        );
        // A prefix without its code after a zero byte is the number 1.
        assert_eq!(
            start_codes(&[0, 0, 1, 0x01, 9, 0, 0, 0, 1]),
            [start_code(0x101, 4, 5), start_code(1, 9, 0)]
        );
        // Three zero bytes at the end are no such number, and neither are four bytes of which
        // the first is the code of the last start code: FFmpeg looks at what follows the code.
        assert_eq!(
            start_codes(&[0, 0, 1, 0x01, 9, 0, 0, 0]),
            [start_code(0x101, 4, 4)]
        );
        assert_eq!(
            start_codes(&[0, 0, 1, 0x00, 0, 0, 7]),
            [start_code(0x100, 4, 3)]
        );
        assert_eq!(start_codes(&[0, 0, 0, 0]), [start_code(0, 4, 0)]);
    }

    #[test]
    fn a_code_is_not_the_start_of_the_next_prefix() {
        // The picture start code 00 with 00 01 B5 after it: FFmpeg and the parser look for the
        // next prefix after the code, and find none.
        assert_eq!(
            start_codes(&[0, 0, 1, 0x00, 0, 1, 0xB5, 9]),
            [start_code(0x100, 4, 4)]
        );
    }

    #[test]
    fn a_line_of_the_log_gives_its_start_code() {
        assert_eq!(
            StartCode::logged("1B3 at 4 left 18"),
            Some(start_code(0x1B3, 4, 18))
        );
        assert_eq!(
            StartCode::logged("100 at 10 left 12"),
            Some(start_code(0x100, 10, 12))
        );
        // The last four bytes of a packet that ends in zero stuffing.
        assert_eq!(
            StartCode::logged("  0 at 152 left 0"),
            Some(start_code(0, 152, 0))
        );
        for other in [
            "",
            "1B3",
            "1B3 at 4 left",
            "1B3 at 4 left 18 more",
            "1B3 in 4 left 18",
            "2B3 at 4 left 18",
            "1B3 at -4 left 18",
        ] {
            assert_eq!(StartCode::logged(other), None, "{other}");
        }
    }

    #[test]
    fn the_start_codes_logged_are_put_together_packet_by_packet() {
        let first = start_codes(&PACKET);
        let second = start_codes(&PACKET[..15]);
        let mut logged = Logged::default();
        assert_eq!(logged.take(), Vec::<Vec<StartCode>>::new());
        for &start_code in first.iter().chain(&second) {
            logged.log(start_code);
        }
        assert_eq!(logged.take(), [first, second]);
        assert_eq!(logged.take(), Vec::<Vec<StartCode>>::new());
    }

    #[test]
    fn a_packet_of_the_same_start_codes_as_the_one_before_is_another_packet() {
        let packet = start_codes(&PACKET);
        let mut logged = Logged::default();
        for &start_code in packet.iter().chain(&packet) {
            logged.log(start_code);
        }
        assert_eq!(logged.take(), [packet.clone(), packet]);
    }

    #[test]
    fn what_ffmpeg_logs_must_be_what_was_sent_in_the_order_sent() {
        let mut sent = Sent::opened_with(&PACKET[..6]);
        sent.send(&PACKET, Some(100));
        sent.send(&PACKET[..15], Some(200));
        assert_eq!(sent.all_found(), Err(NotFound(Some(100))));
        // The configuration, before the first packet.
        assert_eq!(sent.found(&start_codes(&PACKET[..6])), Ok(()));
        assert_eq!(sent.found(&start_codes(&PACKET)), Ok(()));
        assert_eq!(sent.all_found(), Err(NotFound(Some(200))));
        assert_eq!(sent.found(&start_codes(&PACKET[..15])), Ok(()));
        assert_eq!(sent.all_found(), Ok(()));
        // A third packet was not sent.
        assert_eq!(sent.found(&start_codes(&PACKET)), Err(NotFound(None)));
    }

    #[test]
    fn a_configuration_as_long_as_the_first_packet_is_logged_as_one_with_it() {
        // The configuration is a sequence header, and the first packet has as many bytes and
        // starts with zero stuffing, so its first start code stands after the configuration's.
        const CONFIGURATION: [u8; 12] = [0, 0, 1, 0xB3, 9, 9, 9, 9, 9, 9, 9, 9];
        const FIRST: [u8; 12] = [0, 0, 0, 0, 1, 0x00, 9, 0, 0, 1, 0x01, 9];
        let mut logged = Logged::default();
        let (configuration, first) = (start_codes(&CONFIGURATION), start_codes(&FIRST));
        for &start_code in configuration.iter().chain(&first) {
            logged.log(start_code);
        }
        let logged = logged.take();
        assert_eq!(logged.len(), 1);

        let mut sent = Sent::opened_with(&CONFIGURATION);
        sent.send(&FIRST, Some(100));
        assert_eq!(sent.found(&logged[0]), Ok(()));
        assert_eq!(sent.all_found(), Ok(()));

        // FFmpeg read the packet's last start code as data.
        let mut sent = Sent::opened_with(&CONFIGURATION);
        sent.send(&FIRST, Some(100));
        assert_eq!(sent.found(&logged[0][..2]), Err(NotFound(Some(100))));
    }

    #[test]
    fn the_start_codes_of_a_later_packet_do_not_stand_for_an_earlier_one() {
        // FFmpeg read the last start code of the first packet as data. What it logged for that
        // packet is what seizurecheck read in the second, and the first packet is the one at fault.
        let mut second = PACKET;
        second[18..].copy_from_slice(&[9; 4]);
        let mut sent = Sent::default();
        sent.send(&PACKET, Some(100));
        sent.send(&second, Some(200));
        let mut logged = start_codes(&PACKET);
        logged.pop();
        assert_eq!(logged, start_codes(&second));
        assert_eq!(sent.found(&logged), Err(NotFound(Some(100))));
    }

    #[test]
    fn a_packet_without_a_start_code_waits_for_nothing() {
        let mut sent = Sent::default();
        sent.send(&[9, 9, 9, 9, 9], Some(100));
        assert_eq!(sent.all_found(), Ok(()));
    }

    #[test]
    fn a_start_code_ffmpeg_reads_as_data_is_missed() {
        // FFmpeg's slice decoder used the bytes up to the last start code, the second slice's
        // included, so FFmpeg logs no start code for that slice.
        let mut sent = Sent::default();
        let mut packet = PACKET.to_vec();
        packet.extend([9, 0, 0, 1, 0x03, 9]);
        sent.send(&packet, Some(100));
        let mut logged = start_codes(&packet);
        logged.remove(3);
        assert_eq!(sent.found(&logged), Err(NotFound(Some(100))));
        assert_eq!(sent.all_found(), Err(NotFound(Some(100))));
    }
}
