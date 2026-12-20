//! Check a parser timestamp against the start of its video PES. The H.264
//! parser can fill in PTS from picture timing messages even with NOFILLIN.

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
    let [0, 0, 1, 0xe0..=0xef, _, _, header, flags, length, data @ ..] = packet.get(start..)?
    else {
        return None;
    };
    if header & 0xf0 != 0x80 || data.len() < usize::from(*length) {
        return None;
    }
    let prefix = flags >> 6;
    match prefix {
        0 => return Some(Time::Missing),
        2 if *length >= 5 => {}
        3 if *length >= 10 => {}
        _ => return None,
    }
    // PTS has three groups of 3, 15 and 15 bits, each followed by a marker.
    let &[high, middle_hi, middle_lo, low_hi, low_lo, ..] = data else {
        return None;
    };
    if high >> 4 != prefix || high & middle_lo & low_lo & 1 != 1 {
        return None;
    }
    let pts = (i64::from((high >> 1) & 7) << 30)
        | (i64::from(u16::from_be_bytes([middle_hi, middle_lo]) >> 1) << 15)
        | i64::from(u16::from_be_bytes([low_hi, low_lo]) >> 1);
    Some(Time::Stated(pts))
}

#[cfg(test)]
mod tests {
    use super::{Time, time};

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
