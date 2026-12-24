//! How often an animated GIF or animated WebP states that it plays, how many of its frames have a
//! delay of 0 as browsers read it, and the times browsers give the frames of a GIF.
//!
//! FFmpeg's demuxers read the count only to repeat the packets when a caller asks for it, and
//! hand it on nowhere, so this module reads it from the file. The APNG count is read with the
//! frame delays in `apng.rs`. Why the count is read and the loop stays:
//! `docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.
//! FFmpeg gives a delay of 0 the 100 ms a browser shows, and the frames it hands on do not show
//! that the file stated 0, so this module counts them too. Why:
//! `docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.
//! A GIF image without a graphic control extension gets the delay of the image before it from
//! FFmpeg, where browsers show it for 100 ms, so this module gives such a GIF the times browsers
//! show. Why:
//! `docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read};
use std::num::NonZeroU32;
use std::path::Path;

use crate::apng::{Delays, Timing};
use crate::info::PlayCount;
use crate::shown_delays::SHOWN_FRAMES_PER_SECOND;
use crate::stated_length::Statement;

/// The length of a GIF's signature.
const GIF_SIGNATURE_LENGTH: usize = 6;

const GIF_SIGNATURES: [&[u8; GIF_SIGNATURE_LENGTH]; 2] = [b"GIF87a", b"GIF89a"];

/// GIF states delays in hundredths of a second, and FFmpeg times its frames in them.
const GIF_TICKS_PER_SECOND: u16 = 100;

/// The delay FFmpeg's GIF parser gives a frame while the last delay it read is 0, in hundredths
/// of a second (`s->duration = g->delay ? g->delay : 10` in `gif_parser.c`).
const FFMPEG_DELAY_OF_0: u16 = 10;

/// The length of a GIF's signature and logical screen descriptor.
const GIF_HEADER_LENGTH: usize = 13;

/// Where the flags of the global colour table stand in a GIF's header.
const GIF_SCREEN_FLAGS: usize = 10;

/// The length of an image descriptor after its separator, the flags of its colour table last.
const IMAGE_DESCRIPTOR_LENGTH: usize = 9;

const EXTENSION_INTRODUCER: u8 = 0x21;
const APPLICATION_EXTENSION_LABEL: u8 = 0xff;
const GRAPHIC_CONTROL_LABEL: u8 = 0xf9;
const IMAGE_SEPARATOR: u8 = 0x2c;

/// The byte that ends a GIF.
const GIF_TRAILER: u8 = 0x3b;

/// The flag of a colour table that follows, and the bits of its size.
const COLOUR_TABLE_FLAG: u8 = 0x80;
const COLOUR_TABLE_SIZE_BITS: u8 = 0x07;

/// The length of the block of a graphic control extension, and where its delay starts, as 16 bits
/// low byte first.
const GRAPHIC_CONTROL_LENGTH: usize = 4;
const GRAPHIC_CONTROL_DELAY_OFFSET: usize = 1;

/// The length of the name of the application an application extension is for.
const APPLICATION_NAME_LENGTH: usize = 11;

/// The applications whose extension states how often a GIF plays, as browsers read them.
const LOOPING_APPLICATIONS: [&[u8; APPLICATION_NAME_LENGTH]; 2] = [b"NETSCAPE2.0", b"ANIMEXTS1.0"];

/// The sub-block of a looping extension: its identifier 1 and the number of plays after the
/// first as 16 bits, low byte first.
const LOOPING_SUB_BLOCK_LENGTH: usize = 3;
const LOOPING_SUB_BLOCK_ID: u8 = 1;

/// The length of the name of a RIFF chunk, of its size, and of its header: the name and the size.
pub(crate) const RIFF_NAME_LENGTH: usize = 4;
const RIFF_SIZE_LENGTH: usize = 4;
pub(crate) const RIFF_CHUNK_HEADER_LENGTH: usize = RIFF_NAME_LENGTH + RIFF_SIZE_LENGTH;

/// The RIFF header of a WebP file: `RIFF`, the size, `WEBP`.
pub(crate) const WEBP_HEADER_LENGTH: usize = RIFF_CHUNK_HEADER_LENGTH + RIFF_NAME_LENGTH;

/// The length of the data of an `ANIM` chunk: a background colour and the number of plays.
/// FFmpeg refuses an animated WebP whose `ANIM` chunk has another length
/// (`webp_anim_dec.c`).
const ANIM_LENGTH: u32 = 6;

/// Where the number of plays starts in the data of an `ANIM` chunk.
const ANIM_PLAYS_OFFSET: usize = 4;

/// The data of an `ANMF` chunk up to its frame's delay, and where the delay starts, as 24 bits
/// low byte first.
const ANMF_HEADER_LENGTH: u32 = 16;
const ANMF_DELAY_OFFSET: usize = 12;

/// What a GIF or an animated WebP states that FFmpeg does not hand on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stated {
    /// How the frames get their times.
    pub(crate) timing: Timing,
    /// How often the file states that it plays. `None` for a file that does not start like a GIF
    /// or a WebP, and for a WebP without an `ANIM` chunk.
    pub(crate) plays: Option<PlayCount>,
    /// The frames whose delay is 0 as browsers read it: stated as 0, or, in a GIF, not stated.
    pub(crate) zero_delays: u64,
}

impl Default for Stated {
    fn default() -> Self {
        Self {
            timing: Timing::AsRead,
            plays: None,
            zero_delays: 0,
        }
    }
}

/// The delay a GIF states for one image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageDelay {
    /// A graphic control extension before the image states this delay, in hundredths.
    Stated(u16),
    /// No graphic control extension stands between the image and the one before it.
    Missing,
    /// The graphic control extension is shorter than its 4 bytes, or has more blocks after the
    /// first, and FFmpeg reads its delay from other bytes than browsers do.
    Unusual,
}

/// The images of a GIF and their delays, as far as the blocks were read.
struct Images {
    /// The delay of each image.
    delays: Vec<ImageDelay>,
    /// Whether FFmpeg's parser splits the file into one frame per image, as far as this module
    /// knows: the blocks end at the end of the file, or at a trailer that ends it, and no second
    /// image comes before the first extension.
    one_frame_each: bool,
}

/// What the GIF at `path` states.
pub(crate) fn of_gif(path: &Path) -> io::Result<Stated> {
    gif(BufReader::new(File::open(path)?))
}

/// What the animated WebP at `path` states.
pub(crate) fn of_webp(path: &Path) -> io::Result<Stated> {
    webp(BufReader::new(File::open(path)?))
}

/// A count of every play, the first included, with 0 for ever, as APNG and WebP state it.
pub(crate) fn counting_every_play(count: u32) -> PlayCount {
    NonZeroU32::new(count).map_or(PlayCount::Forever, PlayCount::Times)
}

/// The count a GIF's looping extension stores, which counts the plays after the first, with 0
/// for ever. Chrome reads it this way: Wuffs adds one to it (`decode_ae` in
/// `std/gif/decode_gif.wuffs`), and Skia takes one off again for its count of repetitions
/// (`SkWuffsCodec::onGetRepetitionCount`). FFmpeg's demuxer takes it for every play, and seizurecheck
/// never asks it to repeat the packets.
fn counting_the_plays_after_the_first(count: u16) -> PlayCount {
    if count == 0 {
        PlayCount::Forever
    } else {
        PlayCount::Times(NonZeroU32::MIN.saturating_add(u32::from(count)))
    }
}

/// Fills `buffer`, or gives `false` when the file ends first.
pub(crate) fn filled(file: &mut impl Read, buffer: &mut [u8]) -> io::Result<bool> {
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
pub(crate) fn skipped(file: &mut impl Read, length: u64) -> io::Result<bool> {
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

/// A GIF graphic control extension whose label was read, read to its end.
enum GraphicControl {
    /// The extension states this delay, in hundredths of a second.
    Delay(u16),
    /// A block shorter than 4 bytes, or more blocks after the first.
    Unusual,
    /// The file ends inside the extension.
    Cut,
}

/// Reads a GIF graphic control extension whose label was read, to its end. A block longer than
/// its 4 bytes is read by its first 4, as Firefox and FFmpeg read it. A shorter block, or a
/// second block, is unusual: FFmpeg reads its delay from other bytes than browsers do.
fn graphic_control(file: &mut impl Read) -> io::Result<GraphicControl> {
    let Some(length) = byte(file)? else {
        return Ok(GraphicControl::Cut);
    };
    let mut block = [0; GRAPHIC_CONTROL_LENGTH];
    let control = if usize::from(length) >= GRAPHIC_CONTROL_LENGTH {
        if !filled(file, &mut block)?
            || !skipped(file, u64::from(length) - GRAPHIC_CONTROL_LENGTH as u64)?
        {
            return Ok(GraphicControl::Cut);
        }
        GraphicControl::Delay(u16::from_le_bytes([
            block[GRAPHIC_CONTROL_DELAY_OFFSET],
            block[GRAPHIC_CONTROL_DELAY_OFFSET + 1],
        ]))
    } else {
        if !skipped(file, u64::from(length))? {
            return Ok(GraphicControl::Cut);
        }
        GraphicControl::Unusual
    };
    Ok(match byte(file)? {
        None => GraphicControl::Cut,
        Some(0) => control,
        // FFmpeg's parser reads the delay again from each block.
        Some(length) => {
            if skipped(file, u64::from(length))? && skipped_sub_blocks(file)? {
                GraphicControl::Unusual
            } else {
                GraphicControl::Cut
            }
        }
    })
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

/// Whether the blocks of the GIF that `file` holds reach the trailer that ends every GIF. FFmpeg
/// reads the frames of a GIF cut before it without an error, so without this check such a file
/// gets a verdict on part of the animation. Why it is refused:
/// `docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md`.
pub(crate) fn gif_statement(
    file: &mut BufReader<File>,
    _length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    statement_of_gif(file)
}

/// What [`gif_statement`] gives for `file`. FFmpeg's GIF reader passes over any bytes before the
/// first GIF signature in the file, such as an ID3 tag (`resync` in `libavformat/gifdec.c`), and
/// Chromium 156 does not show such a file, so it is refused with the byte where the signature is.
/// Why: `docs/adr/0320-a-gif-that-does-not-start-with-its-signature-is-refused.md`.
fn statement_of_gif(mut file: impl Read) -> io::Result<Statement> {
    let Some((at, signature)) = first_gif_signature(&mut file)? else {
        return Ok(Statement::Unchecked);
    };
    if at != 0 {
        return Ok(Statement::Short(format!(
            "the GIF signature is at byte {at}, not at the start of the file, and Chromium does \
             not show such a file"
        )));
    }
    Ok(match gif_blocks(signature.as_slice().chain(file))?.1 {
        BlocksEnd::Trailer => Statement::Whole,
        BlocksEnd::FileEnd => {
            Statement::Short("the GIF ends without the trailer that ends every GIF".to_owned())
        }
        BlocksEnd::Other => Statement::Unchecked,
    })
}

/// Where the blocks of a GIF end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlocksEnd {
    /// At the trailer.
    Trailer,
    /// Where the file ends, after a whole block or inside one.
    FileEnd,
    /// At a byte that starts no block, or the file is no GIF.
    Other,
}

/// Reads `file` up to the end of the first GIF signature in it, as FFmpeg looks for it, and gives
/// where that signature starts and the signature, or `None` where the file holds none.
fn first_gif_signature(
    file: &mut impl Read,
) -> io::Result<Option<(u64, [u8; GIF_SIGNATURE_LENGTH])>> {
    // The last bytes read. Its first zeros match no signature.
    let mut window = [0; GIF_SIGNATURE_LENGTH];
    let mut read: u64 = 0;
    while let Some(next) = byte(file)? {
        read += 1;
        window.rotate_left(1);
        window[GIF_SIGNATURE_LENGTH - 1] = next;
        if GIF_SIGNATURES.contains(&&window) {
            return Ok(Some((read - GIF_SIGNATURE_LENGTH as u64, window)));
        }
    }
    Ok(None)
}

/// What a GIF states. It plays by the count of its last looping extension, as Wuffs keeps the
/// last count it reads and Chrome reads every block, and once without one. Its frames get the
/// times of [`gif_timing`]. Nothing for a file that does not start with a GIF signature: Chromium
/// does not show such a file, and its frames keep the times FFmpeg reads. Why:
/// `docs/adr/0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md`.
fn gif(file: impl Read) -> io::Result<Stated> {
    Ok(gif_blocks(file)?.0)
}

/// What a GIF states, and where its blocks end. The blocks are read to the trailer, to anything
/// that is no block, or to where the file ends.
fn gif_blocks(mut file: impl Read) -> io::Result<(Stated, BlocksEnd)> {
    let mut header = [0; GIF_HEADER_LENGTH];
    if !filled(&mut file, &mut header)?
        || !GIF_SIGNATURES
            .iter()
            .any(|signature| header.starts_with(*signature))
    {
        return Ok((Stated::default(), BlocksEnd::Other));
    }
    let mut end = BlocksEnd::FileEnd;
    let mut stored = None;
    let mut images = Images {
        delays: Vec::new(),
        one_frame_each: false,
    };
    let mut extension_seen = false;
    // FFmpeg's parser starts a new frame at an image only after it has seen an extension, so it
    // joins a second image before the first extension to the first.
    let mut joined = false;
    // The delay of the graphic control extension since the last image, which applies to the next.
    let mut delay = ImageDelay::Missing;
    let mut complete = skipped(&mut file, colour_table_length(header[GIF_SCREEN_FLAGS]))?;
    while complete {
        let next = byte(&mut file)?;
        // FFmpeg's parser starts another frame at a GIF signature after the trailer.
        images.one_frame_each = match next {
            None => true,
            Some(GIF_TRAILER) => byte(&mut file)?.is_none(),
            Some(_) => false,
        };
        extension_seen |= next == Some(EXTENSION_INTRODUCER);
        complete = match next {
            Some(EXTENSION_INTRODUCER) => match byte(&mut file)? {
                Some(APPLICATION_EXTENSION_LABEL) => match application(&mut file)? {
                    Application::Looping(count) => {
                        stored = count.or(stored);
                        true
                    }
                    Application::Other => true,
                    Application::Cut => false,
                },
                Some(GRAPHIC_CONTROL_LABEL) => match graphic_control(&mut file)? {
                    GraphicControl::Delay(stated) => {
                        delay = ImageDelay::Stated(stated);
                        true
                    }
                    GraphicControl::Unusual => {
                        delay = ImageDelay::Unusual;
                        true
                    }
                    GraphicControl::Cut => false,
                },
                Some(_) => skipped_sub_blocks(&mut file)?,
                None => false,
            },
            Some(IMAGE_SEPARATOR) => {
                joined |= !extension_seen && !images.delays.is_empty();
                images
                    .delays
                    .push(std::mem::replace(&mut delay, ImageDelay::Missing));
                let mut descriptor = [0; IMAGE_DESCRIPTOR_LENGTH];
                filled(&mut file, &mut descriptor)?
                    // The colour table, then the byte of the code size before the data.
                    && skipped(
                        &mut file,
                        colour_table_length(descriptor[IMAGE_DESCRIPTOR_LENGTH - 1]) + 1,
                    )?
                    && skipped_sub_blocks(&mut file)?
            }
            Some(GIF_TRAILER) => {
                end = BlocksEnd::Trailer;
                false
            }
            Some(_) => {
                end = BlocksEnd::Other;
                false
            }
            None => false,
        };
    }
    images.one_frame_each &= !joined;
    let (timing, zero_delays) = gif_timing(&images);
    let stated = Stated {
        timing,
        plays: Some(stored.map_or(
            PlayCount::Times(NonZeroU32::MIN),
            counting_the_plays_after_the_first,
        )),
        zero_delays,
    };
    Ok((stated, end))
}

/// How the frames of a GIF get their times, and how many of its images have a delay of 0 as
/// browsers read it.
///
/// Firefox and Chromium read the delay of each image from the graphic control extension before
/// it, and take 0 where there is none. FFmpeg's parser keeps the last delay it read, so an
/// image without an extension gets the delay of the one before. Where the two differ, the frames
/// get the browsers' delays, with 0 as the 100 ms they show. A file with an unusual graphic
/// control extension ([`ImageDelay::Unusual`]), or whose frames FFmpeg may split otherwise
/// ([`Images::one_frame_each`]), keeps FFmpeg's times, and counts the delays of 0 it states.
fn gif_timing(images: &Images) -> (Timing, u64) {
    let delays = &images.delays;
    let count = |zero: fn(&ImageDelay) -> bool| {
        u64::try_from(delays.iter().filter(|delay| zero(delay)).count()).unwrap_or(u64::MAX)
    };
    if !images.one_frame_each || delays.contains(&ImageDelay::Unusual) {
        return (
            Timing::AsRead,
            count(|delay| *delay == ImageDelay::Stated(0)),
        );
    }
    let shown = GIF_TICKS_PER_SECOND / SHOWN_FRAMES_PER_SECOND;
    let mut carried = 0;
    let (mut exact, mut read) = (Vec::new(), Vec::new());
    for delay in delays {
        let stated = match *delay {
            ImageDelay::Stated(delay) => {
                carried = delay;
                delay
            }
            ImageDelay::Missing | ImageDelay::Unusual => 0,
        };
        exact.push(i64::from(if stated == 0 { shown } else { stated }));
        read.push(i64::from(if carried == 0 {
            FFMPEG_DELAY_OF_0
        } else {
            carried
        }));
    }
    let zero_delays = count(|delay| matches!(delay, ImageDelay::Stated(0) | ImageDelay::Missing));
    if exact == read {
        return (Timing::AsRead, zero_delays);
    }
    (
        Timing::Exact(Delays::of_durations(
            i32::from(GIF_TICKS_PER_SECOND),
            &exact,
            &read,
        )),
        zero_delays,
    )
}

/// What an animated WebP states: how often it plays by its `ANIM` chunk, and which of its `ANMF`
/// chunks state a delay of 0. The chunks are read to where the file ends. Nothing for a file
/// that is no WebP.
fn webp(mut file: impl Read) -> io::Result<Stated> {
    let mut stated = Stated::default();
    let mut header = [0; WEBP_HEADER_LENGTH];
    if !filled(&mut file, &mut header)?
        || &header[..RIFF_NAME_LENGTH] != b"RIFF"
        || &header[RIFF_CHUNK_HEADER_LENGTH..] != b"WEBP"
    {
        return Ok(stated);
    }
    loop {
        let mut chunk = [0; RIFF_CHUNK_HEADER_LENGTH];
        if !filled(&mut file, &mut chunk)? {
            return Ok(stated);
        }
        let (name, size) = chunk.split_at(RIFF_NAME_LENGTH);
        let length = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
        // The bytes of the chunk read here, and the chunk's padding byte after an odd length.
        let mut read = 0;
        if name == b"ANIM" && length == ANIM_LENGTH {
            let mut data = [0; ANIM_LENGTH as usize];
            if !filled(&mut file, &mut data)? {
                return Ok(stated);
            }
            let count = u16::from_le_bytes([data[ANIM_PLAYS_OFFSET], data[ANIM_PLAYS_OFFSET + 1]]);
            stated.plays = Some(counting_every_play(u32::from(count)));
            read = ANIM_LENGTH;
        } else if name == b"ANMF" && length >= ANMF_HEADER_LENGTH {
            let mut data = [0; ANMF_HEADER_LENGTH as usize];
            if !filled(&mut file, &mut data)? {
                return Ok(stated);
            }
            let delay = &data[ANMF_DELAY_OFFSET..ANMF_DELAY_OFFSET + 3];
            stated.zero_delays += u64::from(delay == [0, 0, 0]);
            read = ANMF_HEADER_LENGTH;
        }
        if !skipped(&mut file, u64::from(length - read) + u64::from(length % 2))? {
            return Ok(stated);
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

    #[test]
    fn the_blocks_of_a_gif_end_at_its_trailer_or_where_the_file_ends() {
        let end = |file: &[u8]| gif_blocks(file).expect("a slice reads").1;
        let whole = gif_with(&[GRAPHIC_CONTROL, IMAGE]);
        assert_eq!(end(&whole), BlocksEnd::Trailer);
        // Bytes after the trailer, such as a second GIF, change nothing.
        assert_eq!(
            end(&[whole.as_slice(), &whole].concat()),
            BlocksEnd::Trailer
        );
        // Cut before the trailer, before the image and inside the image.
        for cut in [1, IMAGE.len() + 1, 5] {
            let file = &whole[..whole.len() - cut];
            assert_eq!(end(file), BlocksEnd::FileEnd, "{cut} bytes cut");
        }
        // A byte that starts no block, and a file that is no GIF.
        let junk = gif_with(&[IMAGE, &[0]]);
        assert_eq!(end(&junk), BlocksEnd::Other);
        assert_eq!(end(b"GIF"), BlocksEnd::Other);
    }

    #[test]
    fn a_gif_behind_other_bytes_is_refused_at_its_first_signature() {
        let statement = |file: &[u8]| statement_of_gif(file).expect("a slice reads");
        let behind = |at: usize| {
            Statement::Short(format!(
                "the GIF signature is at byte {at}, not at the start of the file, and Chromium \
                 does not show such a file"
            ))
        };
        let mut whole = gif_with(&[GRAPHIC_CONTROL, IMAGE]);
        // The older signature, which FFmpeg looks for too.
        whole[..GIF_SIGNATURE_LENGTH].copy_from_slice(b"GIF87a");
        assert_eq!(statement(&whole), Statement::Whole);
        // An empty ID3v2.4 tag, bytes that start like a signature, and one byte.
        for (before, at) in [
            (&b"ID3\x04\0\0\0\0\0\0"[..], 10),
            (b"GGIF8GIF87GIF8", 14),
            (b"x", 1),
        ] {
            assert_eq!(
                statement(&[before, &whole].concat()),
                behind(at),
                "{}",
                String::from_utf8_lossy(before)
            );
        }
        // A signature inside the bytes before is the first one, as FFmpeg finds it.
        assert_eq!(
            statement(&[&b"x GIF89a"[..], &[0; 7], &whole].concat()),
            behind(2)
        );
        assert_eq!(statement(b"no GIF here"), Statement::Unchecked);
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
        gif(gif_with(blocks).as_slice())
            .expect("a slice reads")
            .plays
    }

    /// A graphic control extension with a delay of 0.
    const ZERO: &[u8] = &[0x21, 0xf9, 4, 0, 0, 0, 0, 0];

    /// A graphic control extension of 3 bytes, whose delay FFmpeg reads from other bytes than
    /// browsers do.
    const SHORT: &[u8] = &[0x21, 0xf9, 3, 0, 0, 0, 0];

    /// A graphic control extension with a delay of half a second.
    const HALF_A_SECOND: &[u8] = &[0x21, 0xf9, 4, 0, 50, 0, 0, 0];

    fn stated_by(blocks: &[&[u8]]) -> Stated {
        gif(gif_with(blocks).as_slice()).expect("a slice reads")
    }

    /// The times of frames that FFmpeg reads at the times `read`, as `(start, duration)` in
    /// hundredths of a second.
    fn times_of(timing: &Timing, read: &[(i64, i64)]) -> Vec<(i64, i64)> {
        let Timing::Exact(delays) = timing else {
            return read.to_vec();
        };
        assert_eq!(delays.ticks_per_second, 100);
        (0..)
            .zip(read)
            .map(|(index, (start, duration))| {
                delays
                    .time_of(index, Some(*start), *duration)
                    .expect("FFmpeg's time of the frame")
            })
            .collect()
    }

    #[test]
    fn a_gif_image_whose_graphic_control_states_a_delay_of_0_is_counted() {
        assert_eq!(
            stated_by(&[ZERO, IMAGE, GRAPHIC_CONTROL, IMAGE, ZERO, IMAGE]).zero_delays,
            2
        );
        // An extension with no image after it applies to none.
        assert_eq!(stated_by(&[GRAPHIC_CONTROL, IMAGE, ZERO]).zero_delays, 0);
    }

    #[test]
    fn a_gif_image_without_a_graphic_control_extension_lasts_100_ms() {
        let stated = stated_by(&[HALF_A_SECOND, IMAGE, IMAGE, HALF_A_SECOND, IMAGE]);
        assert_eq!(stated.zero_delays, 1);
        // FFmpeg gives the second image the half second of the first.
        assert_eq!(
            times_of(&stated.timing, &[(0, 50), (50, 50), (100, 50)]),
            [(0, 50), (50, 10), (60, 50)]
        );
    }

    #[test]
    fn a_gif_image_without_a_graphic_control_extension_after_a_delay_of_0_keeps_ffmpeg_s_times() {
        // FFmpeg's 100 ms for a delay of 0 carries over as the 100 ms browsers show.
        let stated = stated_by(&[ZERO, IMAGE, IMAGE, GRAPHIC_CONTROL, IMAGE]);
        assert_eq!(stated.timing, Timing::AsRead);
        assert_eq!(stated.zero_delays, 2);
    }

    #[test]
    fn a_gif_whose_first_image_has_no_graphic_control_extension_keeps_ffmpeg_s_times() {
        let stated = stated_by(&[IMAGE, HALF_A_SECOND, IMAGE]);
        assert_eq!(stated.timing, Timing::AsRead);
        assert_eq!(stated.zero_delays, 1);
    }

    #[test]
    fn a_gif_graphic_control_extension_longer_than_4_bytes_states_its_delay() {
        const LONGER: &[u8] = &[0x21, 0xf9, 6, 0, 0, 0, 0, 7, 7, 0];
        let stated = stated_by(&[HALF_A_SECOND, IMAGE, LONGER, IMAGE]);
        assert_eq!(stated.zero_delays, 1);
        assert_eq!(stated.timing, Timing::AsRead);
    }

    #[test]
    fn a_gif_that_ffmpeg_may_read_otherwise_keeps_ffmpeg_s_times() {
        // A graphic control extension shorter than 4 bytes.
        let short = stated_by(&[HALF_A_SECOND, IMAGE, SHORT, IMAGE, IMAGE]);
        assert_eq!(short.timing, Timing::AsRead);
        assert_eq!(short.zero_delays, 0);
        // A second image before any extension, which FFmpeg's parser joins to the first.
        let forever = looping_extension(b"NETSCAPE2.0", 0);
        let joined = stated_by(&[IMAGE, IMAGE, &forever, HALF_A_SECOND, IMAGE, IMAGE]);
        assert_eq!(joined.timing, Timing::AsRead);
        // The blocks after it are still read.
        assert_eq!(joined.plays, Some(PlayCount::Forever));
        // A byte that is no block, past which FFmpeg's parser joins the rest into one frame.
        let stray = stated_by(&[HALF_A_SECOND, IMAGE, IMAGE, &[0x00], HALF_A_SECOND, IMAGE]);
        assert_eq!(stray.timing, Timing::AsRead);
        // A second GIF after the trailer, where FFmpeg's parser goes on.
        let mut two = gif_with(&[HALF_A_SECOND, IMAGE, IMAGE]);
        two.extend(gif_with(&[IMAGE]));
        assert_eq!(
            gif(two.as_slice()).expect("a slice reads").timing,
            Timing::AsRead
        );
        // A graphic control extension with a second block, whose delay FFmpeg reads from it.
        let two_blocks = stated_by(&[&[0x21, 0xf9, 4, 0, 50, 0, 0, 2, 0, 0, 0], IMAGE, IMAGE]);
        assert_eq!(two_blocks.timing, Timing::AsRead);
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
        assert_eq!(gif(cut.as_slice()).unwrap().plays, Some(PlayCount::Forever));
        let mut cut_before = gif_with(&[IMAGE, IMAGE]);
        cut_before.truncate(cut_before.len() - 4);
        assert_eq!(gif(cut_before.as_slice()).unwrap().plays, Some(times(1)));
    }

    #[test]
    fn a_file_that_is_no_gif_states_nothing() {
        assert_eq!(gif(&b"GIF90a"[..]).unwrap().plays, None);
        assert_eq!(gif(&b""[..]).unwrap().plays, None);
        // A GIF behind other bytes keeps the times and the count of FFmpeg's reading.
        let behind = [&b"ID3\x04\0\0\0\0\0\0"[..], &gif_with(&[ZERO, IMAGE])].concat();
        let stated = gif(behind.as_slice()).unwrap();
        assert_eq!(
            (stated.timing, stated.plays, stated.zero_delays),
            (Timing::AsRead, None, 0)
        );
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
        webp(webp_with(chunks).as_slice())
            .expect("a slice reads")
            .plays
    }

    /// An `ANMF` chunk whose frame has the delay `delay` in milliseconds.
    fn anmf(delay: u32) -> Vec<u8> {
        let mut data = vec![0; 12];
        data.extend(&delay.to_le_bytes()[..3]);
        data.extend([0, 1]);
        chunk(*b"ANMF", &data)
    }

    #[test]
    fn a_webp_frame_that_states_a_delay_of_0_is_counted() {
        let stated = webp(webp_with(&[anim(0), anmf(0), anmf(100), anmf(0), anmf(1)]).as_slice())
            .expect("a slice reads");
        assert_eq!(
            stated,
            Stated {
                timing: Timing::AsRead,
                plays: Some(PlayCount::Forever),
                zero_delays: 2
            }
        );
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
        assert_eq!(webp(&b"RIFF\0\0\0\0WAVE"[..]).unwrap().plays, None);
    }
}
