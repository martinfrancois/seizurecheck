//! The frame delays of an animated PNG at the fraction the file stores.
//!
//! FFmpeg reads an animated PNG in ticks of 1/100,000 s and rounds each delay to the nearest
//! tick, so a delay of 1/30 s becomes 3,333 ticks and 300 such frames end at 9.999 s. This
//! module reads the delays from the file itself and gives the frames their exact times in a time
//! base that holds every delay. Why:
//! `docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md`.
//!
//! The same pass reads how often the file states that it plays, from its `acTL` chunk, and counts
//! the frames that state a delay of 0, which FFmpeg hands on as 100 ms like any other.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::path::Path;

use crate::error::TimestampProblem;
use crate::info::{PlayCount, Rational};
use crate::plays;
use crate::shown_delays;
use crate::stated_length::Statement;
use crate::timing::greatest_common_divisor;

/// The ticks per second FFmpeg reads an animated PNG in.
const FFMPEG_TICKS_PER_SECOND: i64 = 100_000;

/// The frames per second FFmpeg takes for a frame whose delay is 0, its `default_fps`, which
/// seizurecheck sets so that the frame lasts the 100 ms a browser shows it for.
pub(crate) const FRAMES_PER_SECOND_OF_A_ZERO_DELAY: u16 = shown_delays::SHOWN_FRAMES_PER_SECOND;

/// The denominator FFmpeg and the APNG specification take when a frame states 0.
const DENOMINATOR_OF_A_ZERO_DENOMINATOR: u16 = 100;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

/// The length of the data of an `acTL` chunk.
const ANIMATION_CONTROL_LENGTH: u32 = 8;

/// Where the number of plays starts in the data of an `acTL` chunk, after the number of frames.
const PLAYS_OFFSET: usize = 4;

/// The length of the data of an `fcTL` chunk.
const FRAME_CONTROL_LENGTH: u32 = 26;

/// Where the delay's numerator starts in the data of an `fcTL` chunk.
const DELAY_OFFSET: usize = 20;

/// The length of a chunk's header: its length and its name.
const CHUNK_HEADER_LENGTH: usize = 8;

/// The length of the CRC after a chunk's data.
const CRC_LENGTH: i64 = 4;

/// The CRC of every `IEND` chunk, which has no data: the CRC-32 of its type.
const IEND_CRC: [u8; 4] = [0xAE, 0x42, 0x60, 0x82];

/// The longest chunk FFmpeg's APNG probe takes, in bytes of data.
const LONGEST_PROBED_CHUNK: u32 = 0x7fff_ffff;

/// The bytes of an `IHDR` chunk's data after the width and the height.
const IHDR_AFTER_THE_SIZE: i64 = 5;

/// How the frames of an animated PNG or a GIF get their times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Timing {
    /// FFmpeg's times are exact: every delay is a whole number of its ticks.
    AsRead,
    /// The frames get other times than FFmpeg's: the delays of an APNG, exact in
    /// [`Delays::ticks_per_second`], or the delays browsers read in a GIF.
    Exact(Delays),
    /// No time base of 32 bits holds every delay, so the frames keep FFmpeg's rounded times.
    /// The count is the number of frames whose delay FFmpeg rounded.
    Rounded(u64),
}

impl Timing {
    /// The time base and frame rate of the clock, from FFmpeg's. Exact delays need no frame
    /// grid: each frame gets the time the file states.
    pub(crate) fn clock_base(
        &self,
        time_base: Option<Rational>,
        frame_rate: Option<Rational>,
    ) -> (Option<Rational>, Option<Rational>) {
        match self {
            Self::Exact(delays) => (Rational::new((1, delays.ticks_per_second)), None),
            Self::AsRead | Self::Rounded(_) => (time_base, frame_rate),
        }
    }

    /// The number of frames whose delay FFmpeg rounded and the decoder could not hold.
    pub(crate) fn rounded(&self) -> u64 {
        match self {
            Self::Rounded(frames) => *frames,
            Self::AsRead | Self::Exact(_) => 0,
        }
    }

    /// The exact times, when the decoder gives the frames other times than FFmpeg's.
    pub(crate) fn exact(self) -> Option<Delays> {
        match self {
            Self::Exact(delays) => Some(delays),
            Self::AsRead | Self::Rounded(_) => None,
        }
    }
}

/// The exact times of the frames of one pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Delays {
    /// The ticks per second of the exact times.
    pub(crate) ticks_per_second: i32,
    /// When each frame starts, and as the last entry when the last one ends, in those ticks.
    starts: Vec<i64>,
    /// The same in FFmpeg's ticks, as FFmpeg rounds them.
    read: Vec<i64>,
}

/// A frame's time and duration as FFmpeg reads it and as the file states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameTime {
    /// When the frame starts and how long it lasts in FFmpeg's ticks.
    read: (i64, i64),
    /// The same in [`Delays::ticks_per_second`].
    exact: (i64, i64),
}

impl Delays {
    /// The times of frames that last `exact` ticks each, which FFmpeg reads as `read` ticks
    /// each, both in `ticks_per_second`.
    pub(crate) fn of_durations(ticks_per_second: i32, exact: &[i64], read: &[i64]) -> Self {
        let starts = |durations: &[i64]| {
            std::iter::once(0)
                .chain(durations.iter().scan(0, |end, duration| {
                    *end += duration;
                    Some(*end)
                }))
                .collect()
        };
        Self {
            ticks_per_second,
            starts: starts(exact),
            read: starts(read),
        }
    }

    /// Frame `index` of a pass, when the file has that many frames.
    fn frame(&self, index: usize) -> Option<FrameTime> {
        let span = |starts: &[i64]| {
            let (start, end) = (*starts.get(index)?, *starts.get(index + 1)?);
            Some((start, end - start))
        };
        Some(FrameTime {
            read: span(&self.read)?,
            exact: span(&self.starts)?,
        })
    }

    /// The exact start and duration of frame `index` of a pass, to which FFmpeg gave the time
    /// `pts` and the duration `duration` in its ticks. They must be the ones the stated delays
    /// round to, which shows that FFmpeg and the file count the same frames.
    pub(crate) fn time_of(
        &self,
        index: u64,
        pts: Option<i64>,
        duration: i64,
    ) -> Result<(i64, i64), TimestampProblem> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.frame(index))
            .filter(|time| pts == Some(time.read.0) && duration == time.read.1)
            .map(|time| time.exact)
            .ok_or(TimestampProblem::DelayNotAsRead)
    }
}

/// A delay as FFmpeg takes it, in lowest terms: 0 in the denominator means 1/100, and 0 in the
/// numerator means one frame at 10 frames per second.
fn effective(numerator: u16, denominator: u16) -> (i64, i64) {
    let denominator = if denominator == 0 {
        DENOMINATOR_OF_A_ZERO_DENOMINATOR
    } else {
        denominator
    };
    let (numerator, denominator) = if numerator == 0 {
        (1, FRAMES_PER_SECOND_OF_A_ZERO_DELAY)
    } else {
        (numerator, denominator)
    };
    let (numerator, denominator) = (i64::from(numerator), i64::from(denominator));
    let common = greatest_common_divisor(numerator, denominator);
    (numerator / common, denominator / common)
}

/// A delay in FFmpeg's ticks, rounded to the nearest tick and halves away from zero, as
/// FFmpeg's `av_rescale_q` rounds it.
fn as_read((numerator, denominator): (i64, i64)) -> i64 {
    (numerator * FFMPEG_TICKS_PER_SECOND + denominator / 2) / denominator
}

/// How the frames get their times, from the delays of the `fcTL` chunks in file order.
fn timing_of(delays: &[(u16, u16)]) -> Timing {
    let delays: Vec<(i64, i64)> = delays
        .iter()
        .map(|&(numerator, denominator)| effective(numerator, denominator))
        .collect();
    let inexact = delays
        .iter()
        .filter(|&&(_, denominator)| FFMPEG_TICKS_PER_SECOND % denominator != 0)
        .count();
    if inexact == 0 {
        return Timing::AsRead;
    }
    let rounded = Timing::Rounded(u64::try_from(inexact).unwrap_or(u64::MAX));
    let Some(ticks_per_second) = delays
        .iter()
        .try_fold(1_i64, |ticks, &(_, denominator)| {
            let common = greatest_common_divisor(ticks, denominator);
            (ticks / common).checked_mul(denominator)
        })
        .and_then(|ticks| i32::try_from(ticks).ok())
    else {
        return rounded;
    };
    let mut starts = vec![0_i64];
    let mut read = vec![0_i64];
    for &(numerator, denominator) in &delays {
        let exact = i64::from(ticks_per_second) / denominator * numerator;
        match (
            starts.last().and_then(|start| start.checked_add(exact)),
            read.last()
                .and_then(|start| start.checked_add(as_read((numerator, denominator)))),
        ) {
            (Some(start), Some(read_start)) => {
                starts.push(start);
                read.push(read_start);
            }
            _ => return rounded,
        }
    }
    Timing::Exact(Delays {
        ticks_per_second,
        starts,
        read,
    })
}

/// What an APNG file states that FFmpeg does not hand on.
pub(crate) struct Apng {
    /// How the frames get their times.
    pub(crate) timing: Timing,
    /// How often the file states that it plays, when it has an `acTL` chunk.
    pub(crate) plays: Option<PlayCount>,
    /// The frames whose stated delay is 0.
    pub(crate) zero_delays: u64,
}

/// How the frames of the APNG file at `path` get their times, and how often it plays.
pub(crate) fn read(path: &Path) -> io::Result<Apng> {
    let chunks = chunks(&mut BufReader::new(File::open(path)?))?.map(|(chunks, _)| chunks);
    Ok(chunks.map_or(
        Apng {
            timing: Timing::AsRead,
            plays: None,
            zero_delays: 0,
        },
        |chunks| Apng {
            timing: timing_of(&chunks.delays),
            plays: chunks.plays.map(plays::counting_every_play),
            zero_delays: chunks
                .delays
                .iter()
                .filter(|&&(numerator, _)| numerator == 0)
                .count()
                .try_into()
                .unwrap_or(u64::MAX),
        },
    ))
}

/// What the animation chunks of an APNG file hold.
struct Chunks {
    /// The delays of the `fcTL` chunks, as numerator and denominator in file order.
    delays: Vec<(u16, u16)>,
    /// The number of plays of the first `acTL` chunk, when there is one.
    plays: Option<u32>,
}

/// Whether the chunks of the animated PNG that `file` holds reach the `IEND` chunk that ends
/// every PNG. FFmpeg reads the frames of a file cut before it without an error, so without this
/// check such a file gets a verdict on part of the animation. Why it is refused:
/// `docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md`.
pub(crate) fn statement(
    file: &mut BufReader<File>,
    _length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    Ok(match chunks(file)? {
        None => Statement::Unchecked,
        Some((_, true)) => Statement::Whole,
        Some((_, false)) => Statement::Short(
            "the animated PNG ends without the IEND chunk that ends every PNG".to_owned(),
        ),
    })
}

/// The animation chunks of a PNG file, and whether they reach the end of its `IEND` chunk, which
/// holds no data and the CRC every `IEND` chunk has. Why:
/// `docs/adr/0540-an-iend-chunk-counts-only-without-data-and-with-its-crc.md`. The file's other
/// chunks are skipped unread. `None` for a file that is no PNG. A file whose chunks end early
/// gives the chunks up to there, as FFmpeg reads the frames up to there.
fn chunks<R: Read + Seek>(file: &mut BufReader<R>) -> io::Result<Option<(Chunks, bool)>> {
    let mut signature = [0; SIGNATURE.len()];
    if !plays::filled(file, &mut signature)? || signature != SIGNATURE {
        return Ok(None);
    }
    let mut chunks = Chunks {
        delays: Vec::new(),
        plays: None,
    };
    loop {
        let mut header = [0; CHUNK_HEADER_LENGTH];
        if !plays::filled(file, &mut header)? {
            return Ok(Some((chunks, false)));
        }
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        match &header[4..] {
            // After the first `fcTL` chunk, FFmpeg stops at the chunk's type. Where it read the
            // frames before without an error, a cut in its CRC, or a damaged length or type that
            // gives a chunk of that type data or another CRC, shows only here. One after `IHDR`
            // and before the first `fcTL` chunk FFmpeg copies into the header it decodes first,
            // where it ends the decoding with an error of its own, such as "IEND without all
            // image", unless a damaged chunk already ended it, such as one in place of `IHDR` or
            // a first `fcTL` chunk of the wrong length after it.
            b"IEND" => {
                let mut crc = [0; IEND_CRC.len()];
                let whole = length == 0 && plays::filled(file, &mut crc)? && crc == IEND_CRC;
                return Ok(Some((chunks, whole)));
            }
            b"acTL" if length == ANIMATION_CONTROL_LENGTH && chunks.plays.is_none() => {
                let mut data = [0; ANIMATION_CONTROL_LENGTH as usize];
                if !plays::filled(file, &mut data)? {
                    return Ok(Some((chunks, false)));
                }
                chunks.plays = Some(u32::from_be_bytes([
                    data[PLAYS_OFFSET],
                    data[PLAYS_OFFSET + 1],
                    data[PLAYS_OFFSET + 2],
                    data[PLAYS_OFFSET + 3],
                ]));
                file.seek_relative(CRC_LENGTH)?;
            }
            b"fcTL" if length == FRAME_CONTROL_LENGTH => {
                let mut data = [0; FRAME_CONTROL_LENGTH as usize];
                if !plays::filled(file, &mut data)? {
                    return Ok(Some((chunks, false)));
                }
                let at = |offset: usize| u16::from_be_bytes([data[offset], data[offset + 1]]);
                chunks.delays.push((at(DELAY_OFFSET), at(DELAY_OFFSET + 2)));
                file.seek_relative(CRC_LENGTH)?;
            }
            _ => file.seek_relative(i64::from(length) + CRC_LENGTH)?,
        }
    }
}

/// Whether the file at `path` passes the test of FFmpeg's APNG probe (`apng_probe` in
/// `libavformat/apngdec.c`) when the test reads the whole file. FFmpeg reads only the first 2,048
/// bytes of a file to choose its reader, and gives a PNG file whose chunks up to the first `IDAT`
/// chunk do not fit them to its reader of still pictures, which reads the default image alone.
/// seizurecheck opens a file that passes here with the APNG reader. A file it cannot read does not
/// pass, and FFmpeg's choice stands. Only a regular file is read: the bytes of a pipe would be
/// gone before FFmpeg reads them. Why:
/// `docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md`.
pub(crate) fn is_animated(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
        && File::open(path)
            .and_then(regular_file_passes)
            .unwrap_or(false)
}

/// Whether `file` passes the test, read only when it is a regular file: the path may name
/// another file by the time it is opened.
fn regular_file_passes(file: File) -> io::Result<bool> {
    if !file.metadata()?.is_file() {
        return Ok(false);
    }
    passes_the_probe(BufReader::new(file))
}

/// The test of `apng_probe`: the PNG signature, then up to the first `IDAT` chunk an `IHDR`
/// chunk of 13 bytes with a size FFmpeg takes and after it an `acTL` chunk of 8 bytes that
/// states at least one frame, or a second such `IHDR` chunk, which the probe counts alike.
/// Every chunk before the `IDAT` chunk is whole.
fn passes_the_probe(mut file: impl Read + Seek) -> io::Result<bool> {
    let mut signature = [0; SIGNATURE.len()];
    if !plays::filled(&mut file, &mut signature)? || signature != SIGNATURE {
        return Ok(false);
    }
    // How many `IHDR` and `acTL` chunks were read, counted as the probe counts them. Past 2 no
    // chunk passes, so the count stops there.
    let mut found = 0_u8;
    loop {
        let mut header = [0; CHUNK_HEADER_LENGTH];
        if !plays::filled(&mut file, &mut header)? {
            return Ok(false);
        }
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        if length > LONGEST_PROBED_CHUNK {
            return Ok(false);
        }
        let rest = match &header[4..] {
            b"IDAT" => return Ok(found == 2),
            b"IHDR" => {
                let mut size = [0; 8];
                if length != 13 || !plays::filled(&mut file, &mut size)? {
                    return Ok(false);
                }
                let width = u32::from_be_bytes([size[0], size[1], size[2], size[3]]);
                let height = u32::from_be_bytes([size[4], size[5], size[6], size[7]]);
                if found == 2 || !ffmpeg_takes_the_size(width, height) {
                    return Ok(false);
                }
                found += 1;
                IHDR_AFTER_THE_SIZE
            }
            b"acTL" => {
                let mut frames = [0; 4];
                if found != 1
                    || length != ANIMATION_CONTROL_LENGTH
                    || !plays::filled(&mut file, &mut frames)?
                    || frames == [0; 4]
                {
                    return Ok(false);
                }
                found += 1;
                i64::from(ANIMATION_CONTROL_LENGTH) - 4
            }
            _ => i64::from(length),
        };
        // A chunk that ends past the file leaves no header to read after it.
        file.seek_relative(rest + CRC_LENGTH)?;
    }
}

/// Whether FFmpeg takes a picture of `width` by `height` pixels (`av_image_check_size` in
/// `libavutil/imgutils.c`).
fn ffmpeg_takes_the_size(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && 8 * (u128::from(width) + 128) * (u128::from(height) + 128)
            < u128::from(i32::MAX.unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Cursor;

    /// A chunk of `kind` with `data`, and a CRC of zeros.
    fn chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&length[..], &kind, data, &[0; 4]].concat()
    }

    fn header(width: u32, height: u32) -> Vec<u8> {
        let data = [
            &width.to_be_bytes(),
            &height.to_be_bytes(),
            [8, 6, 0, 0, 0].as_slice(),
        ]
        .concat();
        chunk(*b"IHDR", &data)
    }

    fn animation_control(frames: u32) -> Vec<u8> {
        chunk(*b"acTL", &[frames.to_be_bytes(), [0; 4]].concat())
    }

    fn probed(chunks: &[Vec<u8>]) -> bool {
        passes_the_probe(Cursor::new(
            [SIGNATURE.as_slice(), &chunks.concat()].concat(),
        ))
        .expect("read")
    }

    #[test]
    fn the_probe_finds_an_animation_control_chunk_after_any_length_of_other_chunks() {
        let text = chunk(*b"tEXt", &[b'x'; 4096]);
        let image = chunk(*b"IDAT", &[0; 4]);
        assert!(probed(&[
            header(16, 8),
            animation_control(3),
            image.clone()
        ]));
        assert!(probed(&[
            header(16, 8),
            text.clone(),
            animation_control(3),
            image.clone()
        ]));
        assert!(probed(&[
            header(16, 8),
            animation_control(3),
            text.clone(),
            image.clone()
        ]));
        // FFmpeg's probe counts a second `IHDR` chunk as it counts `acTL`.
        assert!(probed(&[header(16, 8), header(16, 8), image.clone()]));
        // The data of the first `IDAT` chunk need not be in the file.
        assert!(probed(&[
            header(16, 8),
            animation_control(3),
            image[..8].to_vec()
        ]));
    }

    #[test]
    fn the_probe_refuses_what_ffmpegs_probe_refuses() {
        let image = chunk(*b"IDAT", &[0; 4]);
        let cases = [
            vec![header(16, 8), image.clone()],
            vec![header(16, 8), animation_control(0), image.clone()],
            vec![animation_control(3), header(16, 8), image.clone()],
            vec![
                header(16, 8),
                header(16, 8),
                animation_control(3),
                image.clone(),
            ],
            vec![header(0, 8), animation_control(3), image.clone()],
            vec![header(16_256, 16_256), animation_control(3), image.clone()],
            vec![header(16, 8), header(16, 8), header(16, 8), image.clone()],
            vec![header(16, 8), animation_control(3)],
            vec![header(16, 8), chunk(*b"tEXt", &[b'x'; 16])[..12].to_vec()],
            // An `IHDR` chunk of 12 bytes and an `acTL` chunk of 7, each followed by one byte
            // more, so that a walk that took them for 13 and 8 bytes would land on the next chunk.
            vec![
                chunk(*b"IHDR", &[0, 0, 0, 16, 0, 0, 0, 8, 8, 6, 0, 0]),
                vec![0],
                animation_control(3),
                image.clone(),
            ],
            vec![
                header(16, 8),
                chunk(*b"acTL", &[0, 0, 0, 3, 0, 0, 0]),
                vec![0],
                image.clone(),
            ],
            // An `IDAT` chunk that states more than 2^31 - 1 bytes.
            vec![
                header(16, 8),
                animation_control(3),
                [[0x80, 0, 0, 0], *b"IDAT"].concat(),
            ],
        ];
        for (index, chunks) in cases.iter().enumerate() {
            assert!(!probed(chunks), "case {index}");
        }
        // A signature with its last byte changed, before chunks that pass.
        let mut file = SIGNATURE.to_vec();
        file[SIGNATURE.len() - 1] = 0;
        file.extend([header(16, 8), animation_control(3), image].concat());
        assert!(!passes_the_probe(Cursor::new(file)).expect("read"));
    }

    #[test]
    fn the_probe_takes_the_largest_picture_ffmpeg_takes() {
        // FFmpeg takes a picture while 8 x (width + 128) x (height + 128) stays below 2^31 - 1.
        assert!(ffmpeg_takes_the_size(16_256, 16_255));
        assert!(!ffmpeg_takes_the_size(16_256, 16_256));
        assert!(!ffmpeg_takes_the_size(i32::MAX.unsigned_abs() + 1, 1));
    }

    #[test]
    fn the_chunks_of_a_png_end_at_its_iend_chunk_or_where_the_file_ends() {
        let reaches_its_end = |file: &[u8]| {
            chunks(&mut BufReader::new(Cursor::new(file)))
                .unwrap()
                .map(|(_, ended)| ended)
        };
        // The CRC of every IEND chunk, the CRC-32 of its type.
        let mut end = chunk(*b"IEND", &[]);
        end[8..].copy_from_slice(&[0xAE, 0x42, 0x60, 0x82]);
        let whole = [
            &SIGNATURE[..],
            &chunk(*b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]),
            &chunk(*b"fcTL", &[0; FRAME_CONTROL_LENGTH as usize]),
            &chunk(*b"IDAT", &[1, 2, 3]),
            &end,
        ]
        .concat();
        assert_eq!(reaches_its_end(&whole), Some(true));
        // Bytes after the IEND chunk change nothing.
        assert_eq!(reaches_its_end(&[&whole[..], &[7; 9]].concat()), Some(true));
        // Cut inside the CRC of the IEND chunk, before the IEND chunk, in the CRC
        // of the data chunk, in the data of the frame's control chunk and in the data of the
        // animation control chunk.
        for cut in [1, 4, 12, 14, 50, 73] {
            let file = &whole[..whole.len() - cut];
            assert_eq!(reaches_its_end(file), Some(false), "{cut} bytes cut");
        }
        // An IEND chunk has no data. One that states data has a damaged length or type, such as
        // the last data chunk of a frame named IEND, which FFmpeg stops before. Here only the
        // length of the IEND chunk is damaged, and its CRC is that of an IEND chunk.
        let mut with_data = end.clone();
        with_data[3] = 1;
        let with_data = [&whole[..whole.len() - end.len()], &with_data].concat();
        assert_eq!(reaches_its_end(&with_data), Some(false));
        // An empty chunk named IEND with another CRC, here that of an empty tIME chunk, as where
        // a length and a type were damaged together. Here it stands before the only frame, where
        // FFmpeg would copy it into the header it decodes first; after the first fcTL chunk,
        // FFmpeg stops at it before the frames after it. The scan refuses it in both places.
        let renamed = [&[0, 0, 0, 0][..], b"IEND", &[0xF9, 0x33, 0xDA, 0xCF]].concat();
        let last_control = whole
            .windows(4)
            .rposition(|bytes| bytes == b"fcTL")
            .expect("the file has frames");
        let last_frame_and_end = &whole[last_control - 4..];
        let early = [
            &whole[..whole.len() - last_frame_and_end.len()],
            &renamed,
            last_frame_and_end,
        ]
        .concat();
        assert_eq!(reaches_its_end(&early), Some(false));
        assert_eq!(reaches_its_end(b"GIF89a"), None);
    }

    #[test]
    fn delays_ffmpeg_holds_keep_its_times() {
        assert_eq!(
            timing_of(&[(1, 10), (1, 100), (7, 1000), (1, 0)]),
            Timing::AsRead
        );
    }

    #[test]
    fn a_thirtieth_of_a_second_is_exact_in_thirtieths() {
        let Timing::Exact(delays) = timing_of(&[(1, 30); 31]) else {
            panic!("1/30 s is not exact in FFmpeg's ticks");
        };
        assert_eq!(delays.ticks_per_second, 30);
        assert_eq!(
            delays.frame(0),
            Some(FrameTime {
                read: (0, 3333),
                exact: (0, 1)
            })
        );
        // Frame 30 starts at exactly 1 s, where FFmpeg puts it at 0.9999 s.
        assert_eq!(
            delays.frame(30),
            Some(FrameTime {
                read: (99_990, 3333),
                exact: (30, 1)
            })
        );
        assert_eq!(delays.frame(31), None);
    }

    #[test]
    fn a_frame_takes_its_exact_time_only_at_the_time_ffmpeg_read_for_it() {
        let Timing::Exact(delays) = timing_of(&[(1, 30); 3]) else {
            panic!("1/30 s is not exact in FFmpeg's ticks");
        };
        assert_eq!(delays.time_of(1, Some(3333), 3333), Ok((1, 1)));
        for (index, pts, duration) in [
            (1, Some(3334), 3333),
            (1, Some(3333), 3334),
            (1, None, 3333),
            (3, Some(9999), 3333),
        ] {
            let problem = delays
                .time_of(index, pts, duration)
                .expect_err("a frame FFmpeg read at another time");
            assert_eq!(problem, TimestampProblem::DelayNotAsRead);
            assert_eq!(
                problem.to_string(),
                "the frame's delay in the file does not match the time FFmpeg read for the frame"
            );
        }
    }

    #[test]
    fn mixed_delays_share_the_least_common_time_base() {
        let Timing::Exact(delays) = timing_of(&[(1, 30), (1, 25), (7, 1000), (1, 3)]) else {
            panic!("the delays are not exact in FFmpeg's ticks");
        };
        assert_eq!(delays.ticks_per_second, 3000);
        let exact: Vec<(i64, i64)> = (0..4)
            .map(|index| delays.frame(index).expect("a frame").exact)
            .collect();
        assert_eq!(exact, [(0, 100), (100, 120), (220, 21), (241, 1000)]);
        // As FFmpeg 8.1.3 reads the same delays: 0, 3333, 7333, 8033, each rounded on its own.
        let read: Vec<(i64, i64)> = (0..4)
            .map(|index| delays.frame(index).expect("a frame").read)
            .collect();
        assert_eq!(read, [(0, 3333), (3333, 4000), (7333, 700), (8033, 33_333)]);
    }

    #[test]
    fn a_zero_delay_is_one_frame_at_10_frames_per_second() {
        let Timing::Exact(delays) = timing_of(&[(0, 30), (1, 0), (3, 7)]) else {
            panic!("3/7 s is not exact in FFmpeg's ticks");
        };
        assert_eq!(delays.ticks_per_second, 700);
        let exact: Vec<(i64, i64)> = (0..3)
            .map(|index| delays.frame(index).expect("a frame").exact)
            .collect();
        assert_eq!(exact, [(0, 70), (70, 7), (77, 300)]);
        let read: Vec<(i64, i64)> = (0..3)
            .map(|index| delays.frame(index).expect("a frame").read)
            .collect();
        assert_eq!(read, [(0, 10_000), (10_000, 1000), (11_000, 42_857)]);
    }

    #[test]
    fn delays_no_32_bit_time_base_holds_keep_ffmpegs_times() {
        // 65,521 and 65,519 are prime, so their least common multiple is above 2^31.
        assert_eq!(timing_of(&[(1, 65_521), (1, 65_519)]), Timing::Rounded(2));
        // 46,337 and 46,327 are prime too, and their product is just below 2^31.
        let Timing::Exact(delays) = timing_of(&[(1, 46_337), (1, 46_327)]) else {
            panic!("a time base below 2^31 holds both delays");
        };
        assert_eq!(delays.ticks_per_second, 2_146_654_199);
    }
}
