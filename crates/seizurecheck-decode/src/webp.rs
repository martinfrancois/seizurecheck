//! What a WebP states that FFmpeg passes over: its ICC profile, as viewers built on libwebp find it, and the
//! length of the file.
//!
//! FFmpeg hands on a profile that the header does not announce, which viewers pass over, and drops one
//! that stands after the frames, which they apply. So this module reads the chunks itself. Why:
//! `docs/adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md`.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use crate::icc::MOST_BYTES;
use crate::plays::{
    RIFF_CHUNK_HEADER_LENGTH, RIFF_NAME_LENGTH, WEBP_HEADER_LENGTH, filled, skipped,
};
use crate::stated_length::Statement;

/// The flag in the first byte of a `VP8X` chunk that announces an ICC profile.
const HAS_A_PROFILE: u8 = 0x20;

/// The profile of the WebP at `path`, or `None` without one. The inner error says why the file does not
/// tell which colours it has.
pub(crate) fn icc_profile(path: &Path) -> io::Result<Result<Option<Vec<u8>>, String>> {
    profile_in(BufReader::new(File::open(path)?))
}

/// The data of the first `ICCP` chunk. The [WebP container specification] lets a reader ignore a second
/// one, and libwebp and FFmpeg do.
///
/// [WebP container specification]: https://developers.google.com/speed/webp/docs/riff_container
fn profile_in(mut file: impl Read) -> io::Result<Result<Option<Vec<u8>>, String>> {
    // What the first `VP8X` chunk says, as FFmpeg reads no other.
    let mut announced = None;
    let mut frames = false;
    if !filled(&mut file, &mut [0; WEBP_HEADER_LENGTH])? {
        return Ok(Ok(None));
    }
    loop {
        let mut chunk = [0; RIFF_CHUNK_HEADER_LENGTH];
        if !filled(&mut file, &mut chunk)? {
            return Ok(Ok(None));
        }
        let length = chunk_length(&chunk);
        let mut read = 0;
        match &chunk[..RIFF_NAME_LENGTH] {
            b"VP8X" if length > 0 => {
                let mut flags = [0];
                if !filled(&mut file, &mut flags)? {
                    return Ok(Ok(None));
                }
                announced.get_or_insert(flags[0] & HAS_A_PROFILE != 0);
                read = 1;
            }
            b"ANMF" => frames = true,
            b"ICCP" => {
                let contradiction = if announced != Some(true) {
                    "its header says that it has none"
                } else if frames {
                    "it stands after the pictures, where not every viewer finds it"
                } else {
                    let mut profile = Vec::new();
                    file.take(length.min(MOST_BYTES))
                        .read_to_end(&mut profile)?;
                    return Ok(Ok(Some(profile)));
                };
                return Ok(Err(format!(
                    "the image has an ICC profile, and {contradiction}. Convert the image to sRGB and \
                     export it without a profile"
                )));
            }
            _ => {}
        }
        if !skipped(&mut file, length - read + length % 2)? {
            return Ok(Ok(None));
        }
    }
}

/// Whether the animated WebP in `file`, which has `length` bytes, is as long as its header states. Why:
/// `docs/adr/0615-an-animated-webp-is-held-against-the-length-its-header-states.md`.
pub(crate) fn statement(
    file: &mut BufReader<File>,
    length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    statement_in(file, length)
}

/// What [`statement`] gives for `file`.
fn statement_in(mut file: impl Read, length: u64) -> io::Result<Statement> {
    let mut header = [0; WEBP_HEADER_LENGTH];
    if !filled(&mut file, &mut header)? {
        return Ok(Statement::Unchecked);
    }
    let stated = chunk_length(&header);
    // A writer that cannot go back leaves the 0 that it starts with.
    if stated == 0 {
        return Ok(Statement::Unstated);
    }
    let stated = RIFF_CHUNK_HEADER_LENGTH as u64 + stated;
    if stated > length {
        return Ok(Statement::Short(format!(
            "the WebP header states a file of {stated} bytes, and the file has {length}"
        )));
    }
    if stated == length {
        return Ok(Statement::Whole);
    }
    // FFmpeg also reads the frames after the stated end.
    let mut at = WEBP_HEADER_LENGTH as u64;
    loop {
        let mut chunk = [0; RIFF_CHUNK_HEADER_LENGTH];
        if !filled(&mut file, &mut chunk)? {
            return Ok(Statement::Whole);
        }
        let data = chunk_length(&chunk);
        let data = data + data % 2;
        let end = at + RIFF_CHUNK_HEADER_LENGTH as u64 + data;
        if chunk.starts_with(b"ANMF") && end > stated {
            return Ok(Statement::Short(format!(
                "the WebP header states a file of {stated} bytes, and a frame of the animation ends at \
                 byte {end}"
            )));
        }
        if !skipped(&mut file, data)? {
            return Ok(Statement::Whole);
        }
        at = end;
    }
}

/// The length that the header of a RIFF chunk states for the data after it.
fn chunk_length(header: &[u8]) -> u64 {
    let size = &header[RIFF_NAME_LENGTH..RIFF_CHUNK_HEADER_LENGTH];
    u64::from(u32::from_le_bytes([size[0], size[1], size[2], size[3]]))
}

#[cfg(test)]
mod tests {
    use super::{profile_in, statement_in};
    use crate::stated_length::Statement;

    fn chunk(name: [u8; 4], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len()).expect("a short chunk");
        let padding = vec![0; data.len() % 2];
        [&name[..], &length.to_le_bytes(), data, &padding].concat()
    }

    fn read(chunks: &[Vec<u8>]) -> Result<Option<Vec<u8>>, String> {
        let file = [b"RIFF\0\0\0\0WEBP".to_vec(), chunks.concat()].concat();
        profile_in(file.as_slice()).expect("a slice reads")
    }

    /// A WebP of one frame of 25 bytes and one of 27, which ends at byte 66 with its padding, and `after`
    /// it. Its header states a file of `stated` bytes.
    fn stating(stated: u32, after: &[u8]) -> Vec<u8> {
        let frames = [chunk(*b"ANMF", &[0; 17]), chunk(*b"ANMF", &[0; 19])].concat();
        let size = stated.saturating_sub(8).to_le_bytes();
        [&b"RIFF"[..], &size, b"WEBP", &frames, after].concat()
    }

    #[test]
    fn a_webp_is_held_against_the_length_its_header_states() {
        let statement = |file: &[u8]| {
            let length = u64::try_from(file.len()).expect("a short file");
            statement_in(file, length).expect("a slice reads")
        };
        let short = |reason: &str| Statement::Short(reason.to_owned());
        let whole = stating(66, b"");
        assert_eq!(whole.len(), 66);
        assert_eq!(statement(&whole), Statement::Whole);

        for (length, reason) in [
            (
                65,
                "the WebP header states a file of 66 bytes, and the file has 65",
            ),
            (
                38,
                "the WebP header states a file of 66 bytes, and the file has 38",
            ),
        ] {
            assert_eq!(statement(&whole[..length]), short(reason));
        }

        // Data after the stated end that is no frame.
        for after in [
            &b"a"[..],
            b"longer than the header of a chunk",
            &chunk(*b"XMP ", b"abc"),
        ] {
            assert_eq!(statement(&stating(66, after)), Statement::Whole);
        }
        let reason = "the WebP header states a file of 66 bytes, and a frame of the animation ends at \
                      byte 92";
        let frame = chunk(*b"ANMF", &[0; 17]);
        assert_eq!(statement(&stating(66, &frame)), short(reason));
        // The stated end lies inside the last frame, before its padding.
        let reason = "the WebP header states a file of 65 bytes, and a frame of the animation ends at \
                      byte 66";
        assert_eq!(statement(&stating(65, b"")), short(reason));

        assert_eq!(statement(&stating(0, b"")), Statement::Unstated);
        assert_eq!(statement(b"RIFF"), Statement::Unchecked);
    }

    #[test]
    fn a_profile_counts_where_the_header_announces_it_before_the_frames() {
        let header = |flags| chunk(*b"VP8X", &[flags, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let (with, without) = (header(0x22), header(0x02));
        let profile = |data: &[u8]| chunk(*b"ICCP", data);
        // A chunk of odd length has a padding byte after it.
        let (exif, frame) = (chunk(*b"EXIF", &[1; 3]), chunk(*b"ANMF", &[0; 17]));

        assert_eq!(
            read(&[with.clone(), exif, profile(b"abc"), frame.clone()]),
            Ok(Some(b"abc".to_vec()))
        );
        let two = [with.clone(), profile(b"abc"), profile(b"d"), frame.clone()];
        assert_eq!(read(&two), Ok(Some(b"abc".to_vec())));
        // An announced profile that is not there: every viewer shows the image without one.
        assert_eq!(read(&[with.clone(), frame.clone()]), Ok(None));
        assert_eq!(read(&[without.clone(), frame.clone()]), Ok(None));
        assert_eq!(read(&[]), Ok(None));
        let two_headers = [with.clone(), without.clone(), profile(b"abc")];
        assert_eq!(read(&two_headers), Ok(Some(b"abc".to_vec())));

        for (chunks, reason) in [
            (
                [without.clone(), with.clone(), profile(b"abc")],
                "its header says that it has none",
            ),
            (
                [without, profile(b"abc"), frame.clone()],
                "its header says that it has none",
            ),
            (
                [with, frame, profile(b"abc")],
                "it stands after the pictures",
            ),
        ] {
            let refused = read(&chunks).unwrap_err();
            let start = format!("the image has an ICC profile, and {reason}");
            assert!(refused.starts_with(&start), "{refused}");
        }
    }
}
