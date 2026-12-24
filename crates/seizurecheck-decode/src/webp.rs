//! The ICC profile of a WebP, as viewers built on libwebp find it.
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
        let (name, size) = chunk.split_at(RIFF_NAME_LENGTH);
        let length = u64::from(u32::from_le_bytes([size[0], size[1], size[2], size[3]]));
        let mut read = 0;
        match name {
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

#[cfg(test)]
mod tests {
    use super::profile_in;

    fn chunk(name: [u8; 4], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len()).expect("a short chunk");
        let padding = vec![0; data.len() % 2];
        [&name[..], &length.to_le_bytes(), data, &padding].concat()
    }

    fn read(chunks: &[Vec<u8>]) -> Result<Option<Vec<u8>>, String> {
        let file = [b"RIFF\0\0\0\0WEBP".to_vec(), chunks.concat()].concat();
        profile_in(file.as_slice()).expect("a slice reads")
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
