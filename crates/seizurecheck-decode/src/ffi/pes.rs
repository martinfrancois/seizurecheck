//! Check a parser timestamp against the start of its video PES. The H.264
//! parser can fill in PTS from picture timing messages even with NOFILLIN.
//! The program stream reader gives a time even when a marker bit is missing.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

use super::{format, sys};

pub(super) struct Headers {
    file: File,
    pid: u16,
    before_sync: u64,
}

impl Headers {
    pub(super) fn open(path: &Path, input: &format::context::Input, stream: usize) -> Option<Self> {
        let pid = u16::try_from(input.stream(stream)?.id()).ok()?;
        let mut size = 0;
        // SAFETY: input owns the open MPEG-TS demuxer and its private option
        // object. av_opt_get_int reads the option and writes to a live i64.
        unsafe {
            let options = (*input.as_ptr()).priv_data;
            if options.is_null()
                || sys::av_opt_get_int(options, c"ts_packetsize".as_ptr(), 0, &raw mut size) < 0
            {
                return None;
            }
        }
        // mpegts.c passes the position after reading 188 bytes minus the raw
        // packet size. That leaves the four M2TS prefix bytes or the preceding
        // packet's 16 parity bytes before the sync byte.
        let before_sync = match size {
            188 => 0,
            192 => 4,
            204 => 16,
            _ => return None,
        };
        Some(Self {
            file: File::open(path).ok()?,
            pid,
            before_sync,
        })
    }

    /// Read only the transport packet at FFmpeg's position. A split header,
    /// a missing position or a different stream leaves the time unproved.
    pub(super) fn time(&mut self, position: isize) -> Option<Time> {
        let start = u64::try_from(position)
            .ok()?
            .checked_add(self.before_sync)?;
        self.file.seek(SeekFrom::Start(start)).ok()?;
        let mut packet = [0; 188];
        self.file.read_exact(&mut packet).ok()?;
        time(&packet, self.pid)
    }
}

pub(super) struct ProgramHeaders {
    file: File,
    stream_id: i32,
}

impl ProgramHeaders {
    pub(super) fn open(path: &Path, input: &format::context::Input, stream: usize) -> Option<Self> {
        let stream_id = input.stream(stream)?.id();
        if !(0x1e0..=0x1ef).contains(&stream_id) {
            return None;
        }
        Some(Self {
            file: File::open(path).ok()?,
            stream_id,
        })
    }

    pub(super) fn time(&mut self, position: isize) -> Option<Time> {
        // Six bytes through the packet length, three through the optional
        // header length, then at most 255 bytes of optional header.
        let start = u64::try_from(position).ok()?;
        let packet = crate::file_bytes::bytes_at(&mut self.file, start, 6 + 3 + 255).ok()?;
        program_time(&packet, self.stream_id)
    }
}

fn program_time(packet: &[u8], stream_id: i32) -> Option<Time> {
    let [0, 0, 1, id, high, low, body @ ..] = packet else {
        return None;
    };
    if 0x100 + i32::from(*id) != stream_id {
        return None;
    }
    let length = usize::from(u16::from_be_bytes([*high, *low]));
    let body = &body[..length.min(body.len())];
    let (prefix, data) = if body.first()? & 0xc0 == 0x80 {
        mpeg2_header(body)?
    } else {
        // MPEG-1 places stuffing and an optional two-byte buffer size before
        // the timestamps. The first nibble distinguishes PTS from PTS and DTS.
        let start = body.iter().position(|&byte| byte != 0xff)?;
        let mut data = &body[start..];
        if data[0] & 0xc0 == 0x40 {
            data = data.get(2..)?;
        }
        match *data.first()? {
            0x0f => return Some(Time::Missing),
            tag @ 0x20..=0x3f => (tag >> 4, data),
            _ => return None,
        }
    };
    if prefix == 3 {
        timestamp(data.get(5..)?, 1)?;
    }
    presentation_time(prefix, data)
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Time {
    Missing,
    Stated(i64),
}

fn time(packet: &[u8; 188], pid: u16) -> Option<Time> {
    // Payload unit start, no transport error or scrambling, and a payload.
    let [sync, high, low, control, length, ..] = *packet;
    if sync != 0x47 || high & 0xc0 != 0x40 || u16::from_be_bytes([high & 0x1f, low]) != pid {
        return None;
    }
    let start = match control >> 4 {
        1 => 4,
        3 => 5 + usize::from(length),
        _ => return None,
    };
    let [0, 0, 1, 0xe0..=0xef, _, _, body @ ..] = packet.get(start..)? else {
        return None;
    };
    let (prefix, data) = mpeg2_header(body)?;
    presentation_time(prefix, data)
}

fn mpeg2_header(body: &[u8]) -> Option<(u8, &[u8])> {
    let [header, flags, length, data @ ..] = body else {
        return None;
    };
    if header & 0xf0 != 0x80 {
        return None;
    }
    Some((flags >> 6, data.get(..usize::from(*length))?))
}

fn presentation_time(prefix: u8, data: &[u8]) -> Option<Time> {
    match prefix {
        0 => return Some(Time::Missing),
        2 => {}
        3 if data.len() >= 10 => {}
        _ => return None,
    }
    timestamp(data, prefix).map(Time::Stated)
}

fn timestamp(data: &[u8], prefix: u8) -> Option<i64> {
    // PTS and DTS have three groups of 3, 15 and 15 bits, each followed by a marker.
    let &[high, middle_hi, middle_lo, low_hi, low_lo, ..] = data else {
        return None;
    };
    if high >> 4 != prefix || high & middle_lo & low_lo & 1 != 1 {
        return None;
    }
    let pts = (i64::from((high >> 1) & 7) << 30)
        | (i64::from(u16::from_be_bytes([middle_hi, middle_lo]) >> 1) << 15)
        | i64::from(u16::from_be_bytes([low_hi, low_lo]) >> 1);
    Some(pts)
}

#[cfg(test)]
mod tests {
    use super::{Time, program_time, time};

    #[test]
    fn mpeg_ps_checks_the_selected_pes_and_all_three_pts_markers() {
        let mut packet = [
            0, 0, 1, 0xe0, 0, 14, 0x80, 0xc0, 10, 0x31, 0, 3, 0x7b, 0xb1, 0x11, 0, 3, 0x5f, 0x91, 0,
        ];
        assert_eq!(program_time(&packet, 0x1e0), Some(Time::Stated(48_600)));
        assert_eq!(program_time(&packet, 0x1e1), None);
        for at in [9, 11, 13, 14, 16, 18] {
            let mut broken = packet;
            broken[at] &= !1;
            assert_eq!(program_time(&broken, 0x1e0), None, "byte {at}");
        }
        for prefix in [0x11, 0x21] {
            let mut broken = packet;
            broken[9] = prefix;
            assert_eq!(program_time(&broken, 0x1e0), None);
        }
        // The last DTS byte lies beyond the declared PES length.
        packet[5] = 12;
        assert_eq!(program_time(&packet, 0x1e0), None);
        packet[7] = 0x80;
        packet[8] = 5;
        packet[9] = 0x21;
        assert_eq!(program_time(&packet, 0x1e0), Some(Time::Stated(48_600)));
        packet[7] = 0;
        assert_eq!(program_time(&packet, 0x1e0), Some(Time::Missing));
    }

    #[test]
    fn mpeg_ps_reads_a_pair_of_mpeg1_timestamps_without_stuffing() {
        let mut packet = [
            0, 0, 1, 0xe0, 0, 11, 0x31, 0, 3, 0x7b, 0xb1, 0x11, 0, 3, 0x5f, 0x91, 0,
        ];
        assert_eq!(program_time(&packet, 0x1e0), Some(Time::Stated(48_600)));
        packet[11] = 0x21;
        assert_eq!(program_time(&packet, 0x1e0), None);
    }

    #[test]
    fn mpeg_ps_reads_an_mpeg1_packet_after_stuffing_and_the_buffer_size() {
        let mut packet = [
            0, 0, 1, 0xe1, 0, 10, 0xff, 0xff, 0x40, 0x01, 0x21, 0, 3, 0x7b, 0xb1, 0,
        ];
        assert_eq!(program_time(&packet, 0x1e1), Some(Time::Stated(48_600)));
        assert_eq!(program_time(&packet[..14], 0x1e1), None);
        for bad in [0x11, 0x20, 0x31] {
            packet[10] = bad;
            assert_eq!(program_time(&packet, 0x1e1), None);
        }
        packet[10] = 0x0f;
        assert_eq!(program_time(&packet, 0x1e1), Some(Time::Missing));
    }

    #[test]
    fn h264_transport_fields_refuse_a_pes_header_split_after_the_pts() {
        let mut packet = [0; 188];
        packet[..5].copy_from_slice(&[0x47, 0x41, 0, 0x30, 169]);
        // Both PTS and DTS are declared. Only the five PTS bytes fit.
        packet[174..]
            .copy_from_slice(&[0, 0, 1, 0xe0, 0, 0, 0x80, 0xc0, 10, 0x31, 0, 7, 0xd8, 0x61]);
        assert_eq!(time(&packet, 256), None);
    }

    #[test]
    fn only_a_complete_time_on_the_selected_video_counts() {
        let mut packet = [0; 188];
        packet[..18].copy_from_slice(&[
            0x47, 0x41, 0, 0x10, 0, 0, 1, 0xe0, 0, 0, 0x80, 0x80, 5, 0x2f, 0xff, 0xff, 0xff, 0xff,
        ]);
        assert_eq!(time(&packet, 256), Some(Time::Stated(8_589_934_591)));
        assert_eq!(time(&packet, 257), None);
        packet[15] &= !1;
        assert_eq!(time(&packet, 256), None);
        packet[3] = 0x30;
        packet[4] = 180;
        assert_eq!(time(&packet, 256), None);
    }
}
