//! Reads the colour chunks of each picture of a PNG stream, as a container or a list of files
//! holds one picture per packet.
//!
//! FFmpeg's PNG decoder copies the colours a picture's `cICP`, `sRGB`, `cHRM` or `gAMA` chunk
//! states to its decoder context as well as to the frame, and leaves the context as it is where
//! a picture states nothing (`populate_avctx_color_fields` in `libavcodec/pngdec.c`). A frame
//! without its own tags takes those of the context, so it carries the colours of another picture.
//! Why: `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use std::fmt;

/// The chunks that state colours or that keep FFmpeg from reading a `gAMA` chunk.
const COLOUR_CHUNKS: [&[u8; 4]; 5] = [b"cICP", b"iCCP", b"sRGB", b"cHRM", b"gAMA"];

/// The signatures FFmpeg's decoder takes, of PNG and of MNG.
const SIGNATURES: [[u8; 8]; 2] = [
    [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
    [0x8a, b'M', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
];

/// The colour chunks of one picture: each chunk's type and data, in the order of the picture.
type Chunks = Vec<([u8; 4], Vec<u8>)>;

/// The colour chunks of the first picture of one PNG stream, against which every later picture
/// is held, and the first picture that differs from it.
#[derive(Debug, Default)]
pub(crate) struct ColourChunks {
    first: Option<Chunks>,
    mixed: Option<Mixed>,
}

/// Pictures of one PNG stream with other colour chunks than the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mixed {
    first: Chunks,
    other: Chunks,
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = |chunks: &[([u8; 4], Vec<u8>)]| {
            if chunks.is_empty() {
                return "none".to_owned();
            }
            chunks
                .iter()
                .map(|(kind, _)| String::from_utf8_lossy(kind).into_owned())
                .collect::<Vec<_>>()
                .join(" and ")
        };
        let (first, mut other) = (names(&self.first), names(&self.other));
        if first == other {
            other = format!("{other} with other values");
        }
        write!(
            formatter,
            "the pictures of the PNG stream state the colours in two ways (colour chunks \
             {first}, then {other}), and FFmpeg can give a frame the colour tags of another \
             picture than its own"
        )
    }
}

impl ColourChunks {
    /// Reads a packet, which holds one picture. An error once a picture, this one or one
    /// before, has other colour chunks than the first. A picture whose chunks cannot be followed
    /// changes nothing: FFmpeg reports it at error level, which ends the decoding as damage.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Mixed> {
        let Some(chunks) = colour_chunks(data) else {
            return self.check();
        };
        let first = self.first.get_or_insert_with(|| chunks.clone());
        if *first != chunks && self.mixed.is_none() {
            self.mixed = Some(Mixed {
                first: first.clone(),
                other: chunks,
            });
        }
        self.check()
    }

    /// An error once a picture differed from the first, from then on.
    fn check(&self) -> Result<(), Mixed> {
        self.mixed.clone().map_or(Ok(()), Err)
    }
}

/// The colour chunks of a picture, wherever they stand. `None` when the picture has no
/// signature FFmpeg takes, or a chunk runs past the end before `IEND`: FFmpeg logs
/// "Invalid PNG signature", "chunk too big" or how many bytes are left at error level
/// (`decode_frame_png` and `decode_frame_common` in `libavcodec/pngdec.c`).
fn colour_chunks(data: &[u8]) -> Option<Chunks> {
    let (signature, mut rest) = data.split_first_chunk::<8>()?;
    if !SIGNATURES.contains(signature) {
        return None;
    }
    let mut found = Vec::new();
    loop {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let (kind, after) = after.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
        let (body, after) = after.split_at_checked(length)?;
        if kind == b"IEND" {
            return Some(found);
        }
        if COLOUR_CHUNKS.contains(&kind) {
            found.push((*kind, body.to_vec()));
        }
        // The check value after the data.
        rest = after.get(4..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chunk with a check value of zeros, which seizurecheck does not look at.
    fn chunk(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let length = u32::try_from(body.len()).unwrap().to_be_bytes();
        [&length[..], &kind, body, &[0; 4]].concat()
    }

    /// A picture with the chunks given between its header and its data.
    fn picture(colour_chunks: &[Vec<u8>]) -> Vec<u8> {
        [
            SIGNATURES[0].to_vec(),
            chunk(*b"IHDR", &[0; 13]),
            colour_chunks.concat(),
            chunk(*b"IDAT", &[1, 2, 3]),
            chunk(*b"IEND", &[]),
        ]
        .concat()
    }

    fn message(check: Result<(), Mixed>) -> String {
        check
            .err()
            .map(|mixed| mixed.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn pictures_with_the_same_colour_chunks_are_read() {
        let gamma = chunk(*b"gAMA", &45_455_u32.to_be_bytes());
        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture(std::slice::from_ref(&gamma))),
            Ok(())
        );
        assert_eq!(chunks.packet(&picture(&[gamma])), Ok(()));
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&picture(&[])), Ok(()));
        assert_eq!(chunks.packet(&picture(&[chunk(*b"pHYs", &[0; 9])])), Ok(()));
    }

    #[test]
    fn pictures_with_other_colour_chunks_are_refused() {
        let gamma = chunk(*b"gAMA", &45_455_u32.to_be_bytes());
        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture(std::slice::from_ref(&gamma))),
            Ok(())
        );
        assert_eq!(
            message(chunks.packet(&picture(&[]))),
            "the pictures of the PNG stream state the colours in two ways (colour chunks gAMA, \
             then none), and FFmpeg can give a frame the colour tags of another picture than \
             its own"
        );
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&picture(&[gamma])), Ok(()));
        let other_gamma = chunk(*b"gAMA", &100_000_u32.to_be_bytes());
        let srgb = chunk(*b"sRGB", &[0]);
        assert_eq!(
            message(chunks.packet(&picture(&[srgb, other_gamma]))),
            "the pictures of the PNG stream state the colours in two ways (colour chunks gAMA, \
             then sRGB and gAMA), and FFmpeg can give a frame the colour tags of another \
             picture than its own"
        );
    }

    #[test]
    fn the_same_chunks_with_other_values_are_refused() {
        let mut chunks = ColourChunks::default();
        let cicp = |range| chunk(*b"cICP", &[1, 1, 0, range]);
        assert_eq!(chunks.packet(&picture(&[cicp(1)])), Ok(()));
        assert!(
            message(chunks.packet(&picture(&[cicp(0)])))
                .contains("(colour chunks cICP, then cICP with other values)")
        );
    }

    #[test]
    fn a_picture_ffmpeg_reports_as_damaged_changes_nothing() {
        let gamma = chunk(*b"gAMA", &45_455_u32.to_be_bytes());
        let whole = picture(std::slice::from_ref(&gamma));
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&whole), Ok(()));
        assert_eq!(chunks.packet(&whole[..whole.len() - 6]), Ok(()));
        assert_eq!(chunks.packet(b"not a picture"), Ok(()));
        assert_eq!(colour_chunks(&whole[..whole.len() - 6]), None);
        assert_eq!(chunks.packet(&whole), Ok(()));
    }
}
