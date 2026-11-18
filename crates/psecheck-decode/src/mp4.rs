//! The length of a fragmented MP4. Check the box sizes separately from the duration, which
//! FFmpeg can derive from the fragments it sees. The movie-wide duration in `mehd` does not
//! establish the length of the selected video track.
//! Why: `docs/adr/0236-fragmented-mp4-box-sizes-show-cuts.md`.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::ops::Range;

use crate::stated_length::Statement;

pub(crate) fn statement<R: Read + Seek>(
    file: &mut R,
    length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    // FFmpeg can seek past the end of an oversized box, or read media bytes as box headers
    // after an undersized one, and return EOF in either case.
    let mut checked = || -> io::Result<Statement> {
        let mut top = 0..length;
        let Some(movie) = find_box(file, &mut top, length, *b"moov")? else {
            return Ok(Statement::Unchecked);
        };
        let Some(extends) = find_box(file, &mut movie.body(), length, *b"mvex")? else {
            return Ok(Statement::Unchecked);
        };
        while BoxHeader::next(file, &mut top, length)?.is_some() {}
        if let Some(header) = find_box(file, &mut extends.body(), length, *b"mehd")? {
            check_movie_extends_header(file, &header)?;
        }
        Ok(Statement::Unstated)
    };
    match checked() {
        Err(error) if error.kind() == ErrorKind::InvalidData => {
            Ok(Statement::Short(error.to_string()))
        }
        result => result,
    }
}

struct BoxHeader {
    kind: [u8; 4],
    body: u64,
    end: u64,
}

impl BoxHeader {
    fn body(&self) -> Range<u64> {
        self.body..self.end
    }

    fn next<R: Read + Seek>(
        file: &mut R,
        boxes: &mut Range<u64>,
        length: u64,
    ) -> io::Result<Option<Self>> {
        let at = boxes.start;
        let available = boxes.end - at;
        if available == 0 {
            return Ok(None);
        }
        if available < 8 {
            return Err(invalid(format!(
                "the MP4 box header at byte {at} is cut short"
            )));
        }

        file.seek(SeekFrom::Start(at))?;
        let mut size = [0; 4];
        let mut kind = [0; 4];
        file.read_exact(&mut size)?;
        file.read_exact(&mut kind)?;
        let mut header_size = 8;
        let size = match u32::from_be_bytes(size) {
            0 => length - at,
            1 if available >= 16 => {
                header_size = 16;
                let mut extended = [0; 8];
                file.read_exact(&mut extended)?;
                u64::from_be_bytes(extended)
            }
            1 => {
                return Err(invalid(format!(
                    "the MP4 box header at byte {at} is cut short"
                )));
            }
            size => u64::from(size),
        };
        if &kind == b"uuid" {
            header_size += 16;
        }
        if !(header_size..=available).contains(&size) {
            let kind = std::str::from_utf8(&kind)
                .ok()
                .filter(|kind| kind.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                .map_or(String::new(), |kind| format!(" {kind}"));
            let reason = if size < header_size {
                format!("its header alone needs {header_size} bytes")
            } else {
                format!("only {available} bytes fit")
            };
            return Err(invalid(format!(
                "the MP4{kind} box at byte {at} states a size of {size} bytes, and {reason}"
            )));
        }
        let end = at + size;
        boxes.start = end;
        Ok(Some(Self {
            kind,
            body: at + header_size,
            end,
        }))
    }
}

fn find_box<R: Read + Seek>(
    file: &mut R,
    boxes: &mut Range<u64>,
    length: u64,
    kind: [u8; 4],
) -> io::Result<Option<BoxHeader>> {
    while let Some(header) = BoxHeader::next(file, boxes, length)? {
        if header.kind == kind {
            return Ok(Some(header));
        }
    }
    Ok(None)
}

/// Check that `mehd` has room for the duration field of its version.
fn check_movie_extends_header<R: Read + Seek>(file: &mut R, header: &BoxHeader) -> io::Result<()> {
    let cut = || {
        invalid(format!(
            "the MP4 mehd box ending at byte {} is cut short",
            header.end
        ))
    };
    if header.end - header.body < 4 {
        return Err(cut());
    }
    file.seek(SeekFrom::Start(header.body))?;
    let mut version_and_flags = [0; 4];
    file.read_exact(&mut version_and_flags)?;
    let duration_bytes = match version_and_flags[0] {
        0 => 4,
        1 => 8,
        _ => return Ok(()),
    };
    if header.end - header.body < 4 + duration_bytes {
        return Err(cut());
    }
    Ok(())
}

fn invalid(reason: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason)
}
