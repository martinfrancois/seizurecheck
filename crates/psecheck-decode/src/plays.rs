//! How often an animated GIF or animated WebP states that it plays.
//!
//! FFmpeg's demuxers read the count only to repeat the packets when a caller asks for it, and
//! hand it on nowhere, so this module reads it from the file. The APNG count is read with the
//! frame delays in `apng.rs`. Why the count is read and the loop stays:
//! `docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read};
use std::num::NonZeroU32;
use std::path::Path;

use crate::info::PlayCount;

const GIF_SIGNATURES: [&[u8; 6]; 2] = [b"GIF87a", b"GIF89a"];

/// The length of a GIF's signature and logical screen descriptor.
const GIF_HEADER_LENGTH: usize = 13;

/// Where the flags of the global colour table stand in a GIF's header.
const GIF_SCREEN_FLAGS: usize = 10;

/// The length of an image descriptor after its separator, the flags of its colour table last.
const IMAGE_DESCRIPTOR_LENGTH: usize = 9;

const EXTENSION_INTRODUCER: u8 = 0x21;
const APPLICATION_EXTENSION_LABEL: u8 = 0xff;
const IMAGE_SEPARATOR: u8 = 0x2c;

/// The flag of a colour table that follows, and the bits of its size.
const COLOUR_TABLE_FLAG: u8 = 0x80;
const COLOUR_TABLE_SIZE_BITS: u8 = 0x07;

/// The length of the name of the application an application extension is for.
const APPLICATION_NAME_LENGTH: usize = 11;

/// The applications whose extension states how often a GIF plays, as browsers read them.
const LOOPING_APPLICATIONS: [&[u8; APPLICATION_NAME_LENGTH]; 2] = [b"NETSCAPE2.0", b"ANIMEXTS1.0"];

/// The sub-block of a looping extension: its identifier 1 and the number of plays after the
/// first as 16 bits, low byte first.
const LOOPING_SUB_BLOCK_LENGTH: usize = 3;
const LOOPING_SUB_BLOCK_ID: u8 = 1;

/// The length of the name of a RIFF chunk, of its size, and of its header: the name and the size.
const RIFF_NAME_LENGTH: usize = 4;
const RIFF_SIZE_LENGTH: usize = 4;
const RIFF_CHUNK_HEADER_LENGTH: usize = RIFF_NAME_LENGTH + RIFF_SIZE_LENGTH;

/// The RIFF header of a WebP file: `RIFF`, the size, `WEBP`.
const WEBP_HEADER_LENGTH: usize = RIFF_CHUNK_HEADER_LENGTH + RIFF_NAME_LENGTH;

/// The length of the data of an `ANIM` chunk: a background colour and the number of plays.
/// FFmpeg refuses an animated WebP whose `ANIM` chunk has another length
/// (`webp_anim_dec.c`).
const ANIM_LENGTH: u32 = 6;

/// Where the number of plays starts in the data of an `ANIM` chunk.
const ANIM_PLAYS_OFFSET: usize = 4;

/// How often the GIF at `path` states that it plays. `None` for a file that does not start like
/// a GIF.
pub(crate) fn of_gif(path: &Path) -> io::Result<Option<PlayCount>> {
    gif(BufReader::new(File::open(path)?))
}

/// How often the animated WebP at `path` states that it plays. `None` for a file that does not
/// start like a WebP and for one without an `ANIM` chunk.
pub(crate) fn of_webp(path: &Path) -> io::Result<Option<PlayCount>> {
    webp(BufReader::new(File::open(path)?))
}

/// A count of every play, the first included, with 0 for ever, as APNG and WebP state it.
pub(crate) fn counting_every_play(count: u32) -> PlayCount {
    NonZeroU32::new(count).map_or(PlayCount::Forever, PlayCount::Times)
}

/// The count a GIF's looping extension stores, which counts the plays after the first, with 0
/// for ever. Chrome reads it this way: Wuffs adds one to it (`decode_ae` in
/// `std/gif/decode_gif.wuffs`), and Skia takes one off again for its count of repetitions
/// (`SkWuffsCodec::onGetRepetitionCount`). FFmpeg's demuxer takes it for every play, and psecheck
/// never asks it to repeat the packets.
fn counting_the_plays_after_the_first(count: u16) -> PlayCount {
    if count == 0 {
        PlayCount::Forever
    } else {
        PlayCount::Times(NonZeroU32::MIN.saturating_add(u32::from(count)))
    }
}

/// Fills `buffer`, or gives `false` when the file ends first.
fn filled(file: &mut impl Read, buffer: &mut [u8]) -> io::Result<bool> {
    match file.read_exact(buffer) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

/// The next byte, or `None` at the end of the file.
fn byte(file: &mut impl Read) -> io::Result<Option<u8>> {
    let mut byte = [0];
    Ok(filled(file, &mut byte)?.then_some(byte[0]))
}

/// Passes over `length` bytes, or gives `false` when the file ends first.
fn skipped(file: &mut impl Read, length: u64) -> io::Result<bool> {
    Ok(io::copy(&mut file.by_ref().take(length), &mut io::sink())? == length)
}

/// The length of the colour table that the flags of a GIF's header or image descriptor announce.
fn colour_table_length(flags: u8) -> u64 {
    if flags & COLOUR_TABLE_FLAG == 0 {
        0
    } else {
        3 << ((flags & COLOUR_TABLE_SIZE_BITS) + 1)
    }
}

/// Passes over GIF sub-blocks up to the empty one that ends them, or gives `false` when the
/// file ends first.
fn skipped_sub_blocks(file: &mut impl Read) -> io::Result<bool> {
    loop {
        match byte(file)? {
            None => return Ok(false),
            Some(0) => return Ok(true),
            Some(length) => {
                if !skipped(file, u64::from(length))? {
                    return Ok(false);
                }
            }
        }
    }
}

/// A GIF application extension whose label was read, read to its end.
enum Application {
    /// A looping extension, with the count it stores when its sub-block holds one.
    Looping(Option<u16>),
    /// Any other application, or a block of another length than an application name. Wuffs and
    /// FFmpeg pass over these too.
    Other,
    /// The file ends inside the extension.
    Cut,
}

/// Reads a GIF application extension whose label was read, to its end.
fn application(file: &mut impl Read) -> io::Result<Application> {
    let Some(length) = byte(file)? else {
        return Ok(Application::Cut);
    };
    let mut name = [0; APPLICATION_NAME_LENGTH];
    let looping = if usize::from(length) == APPLICATION_NAME_LENGTH {
        if !filled(file, &mut name)? {
            return Ok(Application::Cut);
        }
        LOOPING_APPLICATIONS.contains(&&name)
    } else {
        if !skipped(file, u64::from(length))? {
            return Ok(Application::Cut);
        }
        false
    };
    if !looping {
        return Ok(if skipped_sub_blocks(file)? {
            Application::Other
        } else {
            Application::Cut
        });
    }
    let mut sub_block = [0; LOOPING_SUB_BLOCK_LENGTH];
    let count = match byte(file)? {
        None => return Ok(Application::Cut),
        Some(0) => return Ok(Application::Looping(None)),
        Some(length) if usize::from(length) == LOOPING_SUB_BLOCK_LENGTH => {
            if !filled(file, &mut sub_block)? {
                return Ok(Application::Cut);
            }
            (sub_block[0] == LOOPING_SUB_BLOCK_ID)
                .then(|| u16::from_le_bytes([sub_block[1], sub_block[2]]))
        }
        Some(length) => {
            if !skipped(file, u64::from(length))? {
                return Ok(Application::Cut);
            }
            None
        }
    };
    Ok(if skipped_sub_blocks(file)? {
        Application::Looping(count)
    } else {
        Application::Cut
    })
}

/// How often a GIF states that it plays: by the count of its last looping extension, as Wuffs
/// keeps the last count it reads and Chrome reads every block, and once without one. The blocks
/// are read to the trailer, to anything that is no block, or to where the file ends. `None` for
/// a file without a GIF signature.
fn gif(mut file: impl Read) -> io::Result<Option<PlayCount>> {
    let mut header = [0; GIF_HEADER_LENGTH];
    if !filled(&mut file, &mut header)?
        || !GIF_SIGNATURES
            .iter()
            .any(|signature| header.starts_with(*signature))
    {
        return Ok(None);
    }
    let mut stored = None;
    let mut complete = skipped(&mut file, colour_table_length(header[GIF_SCREEN_FLAGS]))?;
    while complete {
        complete = match byte(&mut file)? {
            Some(EXTENSION_INTRODUCER) => match byte(&mut file)? {
                Some(APPLICATION_EXTENSION_LABEL) => match application(&mut file)? {
                    Application::Looping(count) => {
                        stored = count.or(stored);
                        true
                    }
                    Application::Other => true,
                    Application::Cut => false,
                },
                Some(_) => skipped_sub_blocks(&mut file)?,
                None => false,
            },
            Some(IMAGE_SEPARATOR) => {
                let mut descriptor = [0; IMAGE_DESCRIPTOR_LENGTH];
                filled(&mut file, &mut descriptor)?
                    // The colour table, then the byte of the code size before the data.
                    && skipped(
                        &mut file,
                        colour_table_length(descriptor[IMAGE_DESCRIPTOR_LENGTH - 1]) + 1,
                    )?
                    && skipped_sub_blocks(&mut file)?
            }
            _ => false,
        };
    }
    Ok(Some(stored.map_or(
        PlayCount::Times(NonZeroU32::MIN),
        counting_the_plays_after_the_first,
    )))
}

/// How often an animated WebP states that it plays, by its `ANIM` chunk. `None` for a file that
/// is no WebP or has no such chunk.
fn webp(mut file: impl Read) -> io::Result<Option<PlayCount>> {
    let mut header = [0; WEBP_HEADER_LENGTH];
    if !filled(&mut file, &mut header)?
        || &header[..RIFF_NAME_LENGTH] != b"RIFF"
        || &header[RIFF_CHUNK_HEADER_LENGTH..] != b"WEBP"
    {
        return Ok(None);
    }
    loop {
        let mut chunk = [0; RIFF_CHUNK_HEADER_LENGTH];
        if !filled(&mut file, &mut chunk)? {
            return Ok(None);
        }
        let (name, size) = chunk.split_at(RIFF_NAME_LENGTH);
        let length = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
        if name == b"ANIM" && length == ANIM_LENGTH {
            let mut data = [0; ANIM_LENGTH as usize];
            if !filled(&mut file, &mut data)? {
                return Ok(None);
            }
            let count = u16::from_le_bytes([data[ANIM_PLAYS_OFFSET], data[ANIM_PLAYS_OFFSET + 1]]);
            return Ok(Some(counting_every_play(u32::from(count))));
        }
        // A chunk of odd length is followed by a byte of padding.
        if !skipped(&mut file, u64::from(length) + u64::from(length % 2))? {
            return Ok(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::*;

    fn times(plays: u32) -> PlayCount {
        PlayCount::Times(NonZeroU32::new(plays).expect("a count above zero"))
    }

    /// A GIF of 2 by 1 pixels with a global colour table of two entries, `blocks` after it and
    /// the trailer.
    fn gif_with(blocks: &[&[u8]]) -> Vec<u8> {
        let mut file = b"GIF89a".to_vec();
        file.extend([2, 0, 1, 0, 0x80, 0, 0]);
        file.extend([0, 0, 0, 255, 255, 255]);
        for block in blocks {
            file.extend(*block);
        }
        file.push(0x3b);
        file
    }

    /// An image of 2 by 1 pixels with a local colour table of two entries.
    const IMAGE: &[u8] = &[
        0x2c, 0, 0, 0, 0, 2, 0, 1, 0, 0x80, 0, 0, 0, 9, 9, 9, 2, 2, 0x4c, 0x01, 0,
    ];

    /// A graphic control extension with a delay of a tenth of a second.
    const GRAPHIC_CONTROL: &[u8] = &[0x21, 0xf9, 4, 0, 10, 0, 0, 0];

    fn looping_extension(application: &[u8; 11], count: u16) -> Vec<u8> {
        let mut block = vec![0x21, 0xff, 11];
        block.extend(application);
        block.extend([3, 1]);
        block.extend(count.to_le_bytes());
        block.push(0);
        block
    }

    fn of_gif(blocks: &[&[u8]]) -> Option<PlayCount> {
        gif(gif_with(blocks).as_slice()).expect("a slice reads")
    }

    #[test]
    fn a_gif_without_a_looping_extension_plays_once() {
        assert_eq!(
            of_gif(&[GRAPHIC_CONTROL, IMAGE, GRAPHIC_CONTROL, IMAGE]),
            Some(times(1))
        );
    }

    #[test]
    fn a_gif_counts_the_plays_after_the_first() {
        let forever = looping_extension(b"NETSCAPE2.0", 0);
        assert_eq!(of_gif(&[&forever, IMAGE, IMAGE]), Some(PlayCount::Forever));
        let twice_more = looping_extension(b"NETSCAPE2.0", 2);
        assert_eq!(of_gif(&[&twice_more, IMAGE, IMAGE]), Some(times(3)));
        let most = looping_extension(b"NETSCAPE2.0", u16::MAX);
        assert_eq!(of_gif(&[&most, IMAGE]), Some(times(65_536)));
        let older_name = looping_extension(b"ANIMEXTS1.0", 1);
        assert_eq!(of_gif(&[&older_name, IMAGE]), Some(times(2)));
    }

    #[test]
    fn a_gif_looping_extension_counts_also_after_the_first_image() {
        let once_more = looping_extension(b"NETSCAPE2.0", 1);
        assert_eq!(
            of_gif(&[GRAPHIC_CONTROL, IMAGE, &once_more, IMAGE]),
            Some(times(2))
        );
    }

    #[test]
    fn the_last_looping_extension_of_a_gif_counts() {
        let first = looping_extension(b"NETSCAPE2.0", 4);
        let second = looping_extension(b"NETSCAPE2.0", 0);
        assert_eq!(
            of_gif(&[&first, IMAGE, &second, IMAGE]),
            Some(PlayCount::Forever)
        );
        let without_a_count = {
            let mut block = vec![0x21, 0xff, 11];
            block.extend(b"NETSCAPE2.0");
            block.extend([3, 2, 5, 0, 0]);
            block
        };
        assert_eq!(
            of_gif(&[&first, IMAGE, &without_a_count, IMAGE]),
            Some(times(5))
        );
    }

    #[test]
    fn an_application_block_of_another_length_is_passed_over() {
        // Ten bytes where an application name has eleven, then a sub-block and its end.
        let short = [
            0x21, 0xff, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 2, 0x21, 0x2c, 0,
        ];
        let forever = looping_extension(b"NETSCAPE2.0", 0);
        assert_eq!(
            of_gif(&[&short, &forever, IMAGE, IMAGE]),
            Some(PlayCount::Forever)
        );
    }

    #[test]
    fn other_application_extensions_state_no_count() {
        let mut other = vec![0x21, 0xff, 11];
        other.extend(b"XMP DataXMP");
        other.extend([3, 1, 5, 0, 0]);
        let mut wrong_sub_block = vec![0x21, 0xff, 11];
        wrong_sub_block.extend(b"NETSCAPE2.0");
        wrong_sub_block.extend([3, 2, 5, 0, 0]);
        assert_eq!(
            of_gif(&[&other, &wrong_sub_block, IMAGE, IMAGE]),
            Some(times(1))
        );
    }

    #[test]
    fn a_gif_that_ends_early_states_what_it_held_up_to_there() {
        let mut cut = gif_with(&[IMAGE, &looping_extension(b"NETSCAPE2.0", 0), IMAGE]);
        cut.truncate(cut.len() - 4);
        assert_eq!(gif(cut.as_slice()).unwrap(), Some(PlayCount::Forever));
        let mut cut_before = gif_with(&[IMAGE, IMAGE]);
        cut_before.truncate(cut_before.len() - 4);
        assert_eq!(gif(cut_before.as_slice()).unwrap(), Some(times(1)));
    }

    #[test]
    fn a_file_that_is_no_gif_states_nothing() {
        assert_eq!(gif(&b"GIF90a"[..]).unwrap(), None);
        assert_eq!(gif(&b""[..]).unwrap(), None);
    }

    /// A RIFF chunk with its padding byte.
    fn chunk(name: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = name.to_vec();
        chunk.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        chunk.extend(data);
        if data.len() % 2 == 1 {
            chunk.push(0);
        }
        chunk
    }

    fn webp_with(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut file = b"RIFF".to_vec();
        file.extend(u32::try_from(body.len() + 4).unwrap().to_le_bytes());
        file.extend(b"WEBP");
        file.extend(body);
        file
    }

    fn anim(count: u16) -> Vec<u8> {
        let mut data = vec![255, 255, 255, 255];
        data.extend(count.to_le_bytes());
        chunk(*b"ANIM", &data)
    }

    fn of_webp(chunks: &[Vec<u8>]) -> Option<PlayCount> {
        webp(webp_with(chunks).as_slice()).expect("a slice reads")
    }

    #[test]
    fn a_webp_counts_every_play() {
        let header = chunk(*b"VP8X", &[0x12, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
        let frame = chunk(*b"ANMF", &[0; 17]);
        assert_eq!(
            of_webp(&[header.clone(), anim(0), frame.clone()]),
            Some(PlayCount::Forever)
        );
        assert_eq!(
            of_webp(&[header.clone(), anim(1), frame.clone()]),
            Some(times(1))
        );
        assert_eq!(
            of_webp(&[header.clone(), anim(3), frame.clone()]),
            Some(times(3))
        );
        let extra = chunk(*b"ICCP", &[1, 2, 3]);
        assert_eq!(of_webp(&[header, extra, anim(2), frame]), Some(times(2)));
    }

    #[test]
    fn a_webp_without_an_anim_chunk_states_nothing() {
        assert_eq!(of_webp(&[chunk(*b"VP8L", &[0x2f, 0, 0, 0, 0])]), None);
        assert_eq!(of_webp(&[chunk(*b"ANIM", &[0; 4])]), None);
        assert_eq!(webp(&b"RIFF\0\0\0\0WAVE"[..]).unwrap(), None);
    }
}
