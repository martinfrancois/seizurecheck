//! What a container states about the length of its video, and whether the file falls short of
//! it.
//!
//! A file cut at a packet boundary decodes without an error. Where the container states how many
//! frames, packets or bytes the whole file has, or marks the end of the video stream, the file
//! shows the cut itself, and seizurecheck refuses it as damaged once it has read every frame the file
//! has:
//!
//! - AVI: the index, which a writer adds after the last chunk, and the `dwLength` of the stream
//!   header, which every chunk of the stream counts towards. Both are checked where the main
//!   header says the file has an index and the frame counts agree. The `OpenDML` super index of
//!   the video stream must point inside the file.
//! - IVF: the frame count of the file header.
//! - FLV: the `filesize` of the `onMetaData` tag.
//! - ASF: the data packets count of the File Properties Object.
//! - Ogg: the end-of-stream flag on the last page of the video stream.
//! - Fragmented MP4: the size of each top-level box.
//! - MP4 without fragments: the size of each `mdat` or `moof` box after the movie box.
//! - MXF: the footer location stated by the header partition.
//! - GIF: the trailer after the last block.
//! - Animated PNG: the `IEND` chunk after the last frame.
//! - Animated WebP: the size in the RIFF header, which has to reach past every frame too.
//!
//! An AVI, IVF, FLV, ASF or animated WebP file whose writer left the statement out, as one that writes to a pipe
//! can, states no length. A fragmented MP4 gets the same note because its selected video
//! track can end short of the original while its box sizes still fit the file.
//! Why:
//! `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`,
//! for GIF and animated PNG
//! `docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md`,
//! for MP4 without fragments `docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`,
//! and for animated WebP
//! `docs/adr/0615-an-animated-webp-is-held-against-the-length-its-header-states.md`.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use crate::file_bytes::{bytes_at, le32, le64};
use crate::flv_metadata;
use crate::video_file::{ANIMATED_WEBP, APNG, GIF};
use crate::{apng, asf, mp4, mxf, plays, webp};

/// FFmpeg's names for the containers this module reads.
const AVI: &str = "avi";
const IVF: &str = "ivf";
const OGG: &str = "ogg";

/// The latest AVI start, in seconds, retained by FFmpeg's `avi_read_header`.
const AVI_LATEST_START_SECONDS: u64 = 3600;

/// What a container states that the file's end is held against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Statement {
    /// The container is not one of those above, states what it states elsewhere, or states
    /// something seizurecheck does not hold the file against.
    Unchecked,
    /// The length of the selected video stream is unverified.
    Unstated,
    /// The whole file was there when it opened: what it states was checked then.
    Whole,
    /// The file falls short of what its container states, or has frames that the statement leaves out, for
    /// the reason given.
    Short(String),
    /// AVI whose index FFmpeg did not find: the number one past the last chunk of the video
    /// stream, which counts every chunk from the stream's start (`dwStart` plus `dwLength`).
    Chunks(u64),
    /// IVF: the frame count of the file header.
    IvfFrames(u64),
}

/// What the packets of the video stream read so far show about the file's end.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Reached {
    /// How many packets were read.
    packets: u64,
    /// The highest decoding time, in ticks of the stream.
    last_dts: Option<i64>,
    /// The first and the last presentation time.
    first_pts: Option<i64>,
    last_pts: Option<i64>,
    /// The earliest presentation time.
    earliest_pts: Option<i64>,
    /// The largest step between two presentation times one after the other.
    largest_step: Option<i64>,
}

impl Reached {
    /// How many packets of the video stream were read.
    pub(crate) fn packets(&self) -> u64 {
        self.packets
    }

    /// The earliest presentation time of the packets of the video stream read so far.
    pub(crate) fn earliest_pts(&self) -> Option<i64> {
        self.earliest_pts
    }

    /// Takes the times of the next packet of the video stream.
    pub(crate) fn packet(&mut self, dts: Option<i64>, pts: Option<i64>) {
        self.packets += 1;
        if let Some(dts) = dts {
            self.last_dts = Some(self.last_dts.map_or(dts, |last| last.max(dts)));
        }
        if let Some(pts) = pts {
            if let Some(last) = self.last_pts
                && pts > last
            {
                let step = pts - last;
                self.largest_step =
                    Some(self.largest_step.map_or(step, |largest| largest.max(step)));
            }
            self.first_pts.get_or_insert(pts);
            self.earliest_pts = Some(self.earliest_pts.map_or(pts, |earliest| earliest.min(pts)));
            self.last_pts = Some(pts);
        }
    }
}

impl Statement {
    /// Whether the report says that the length of the selected video stream is unverified.
    pub(crate) fn unstated(&self) -> bool {
        *self == Self::Unstated
    }

    /// Why the file falls short of what its container states, once every packet was read, or
    /// `None` when it does not.
    pub(crate) fn falls_short(&self, read: &Reached) -> Option<String> {
        match *self {
            Self::Short(ref why) => Some(why.clone()),
            Self::Chunks(stated) => {
                let reached = read.last_dts.map_or(0, |last| last.saturating_add(1));
                (reached < i64::try_from(stated).unwrap_or(i64::MAX)).then(|| {
                    format!(
                        "the AVI header states an index and {stated} frames of the video stream, \
                         and the file ends without the index after frame {reached}"
                    )
                })
            }
            Self::IvfFrames(stated) => ivf_falls_short(stated, read),
            Self::Unchecked | Self::Unstated | Self::Whole => None,
        }
    }
}

/// Whether an IVF file holds fewer frames than its header states. FFmpeg 2.8 to 6.0 wrote a
/// duration in ticks of the stream's time base in place of the count: the span of the
/// presentation times plus the last frame's duration, or plus the average step rounded down. A
/// header past that span by at most the largest step is taken as one of theirs. Where a tick is
/// a frame, that is the count of the frames read, which the file has.
fn ivf_falls_short(stated: u64, read: &Reached) -> Option<String> {
    if read.packets >= stated {
        return None;
    }
    if let (Some(first), Some(last), Some(largest)) =
        (read.first_pts, read.last_pts, read.largest_step)
    {
        let span = i128::from(last) - i128::from(first);
        let stated = i128::from(stated);
        if span < stated && stated <= span + i128::from(largest) {
            return None;
        }
    }
    Some(format!(
        "the IVF header states {stated} frames, and the file holds {}",
        read.packets
    ))
}

/// What FFmpeg read of a file when it opened it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Opened<'a> {
    /// FFmpeg's name for the container format.
    pub(crate) container: &'a str,
    /// The number FFmpeg gives the video stream.
    pub(crate) stream: usize,
    /// The `filesize` FFmpeg's FLV reader found in the metadata, as it writes a number there.
    pub(crate) filesize: Option<&'a str>,
    /// Whether FFmpeg found an index of the video stream of an AVI file.
    pub(crate) index_found: bool,
}

/// What the container of the file at `path` states about its length.
pub(crate) fn statement(path: &Path, opened: Opened<'_>) -> Statement {
    type Reading = fn(&mut BufReader<File>, u64, usize) -> io::Result<Statement>;
    let Opened {
        container,
        stream,
        filesize,
        index_found,
    } = opened;
    let reading: Reading = match container {
        AVI => avi,
        IVF => ivf,
        asf::NAME => asf,
        OGG => ogg,
        "mxf" => mxf::statement,
        GIF => plays::gif_statement,
        APNG => apng::statement,
        ANIMATED_WEBP => webp::statement,
        name if name.split(',').next() == Some("mov") => mp4::statement,
        flv_metadata::NAME => {
            if let Ok(Some(damage)) = flv_metadata::tag_damage(path) {
                return Statement::Short(damage);
            }
            let length = std::fs::metadata(path).map(|metadata| metadata.len()).ok();
            return flv(filesize, length);
        }
        _ => return Statement::Unchecked,
    };
    let read = || -> io::Result<Statement> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        reading(&mut BufReader::new(file), length, stream)
    };
    // A file seizurecheck cannot read again here gets FFmpeg's reading alone.
    match read().unwrap_or(Statement::Unchecked) {
        // FFmpeg checks at open that the file holds every chunk the index lists. Chunks without
        // data after the last frame count towards `dwLength` and give no packet, so the frames
        // read need not reach it.
        Statement::Chunks(_) if index_found => Statement::Whole,
        stated => stated,
    }
}

/// AVI: the stream header and the `OpenDML` super index of the `stream`th stream, the main
/// header and the `OpenDML` header, as `avi_read_header` in FFmpeg's `libavformat/avidec.c` finds
/// them in the list `hdrl`.
fn avi<R: Read + Seek>(
    file: &mut BufReader<R>,
    length: u64,
    stream: usize,
) -> io::Result<Statement> {
    Ok(avi_headers(file)?.map_or(Statement::Unchecked, |headers| {
        headers.statement(stream, length)
    }))
}

/// The selected AVI stream's complete timing and full-raster declarations, without fallbacks.
pub(crate) fn avi_presentation(path: &Path, stream: usize) -> Option<AviPresentation> {
    let file = File::open(path).ok()?;
    avi_headers(&mut BufReader::new(file))
        .ok()??
        .presentation(stream)
}

fn avi_headers<R: Read + Seek>(file: &mut BufReader<R>) -> io::Result<Option<AviHeaders>> {
    /// The most bytes of the header list read: its stream headers and the `OpenDML` super
    /// indexes come long before this.
    const MOST_HEADER_BYTES: usize = 1 << 20;
    let start = bytes_at(file, 0, 24)?;
    if start.get(0..4) != Some(b"RIFF") || start.get(12..16) != Some(b"LIST") {
        return Ok(None);
    }
    let Some(list_length) = le32(&start, 16) else {
        return Ok(None);
    };
    if start.get(20..24) != Some(b"hdrl") {
        return Ok(None);
    }
    let list_length = usize::try_from(list_length)
        .unwrap_or(usize::MAX)
        .min(MOST_HEADER_BYTES);
    let list = bytes_at(file, 24, list_length.saturating_sub(4))?;
    Ok(Some(AviHeaders::of(&list)))
}

/// Declarations needed to place full-raster AVI pictures without timing fallbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AviPresentation {
    /// Seconds per picture from positive raw `dwScale` and `dwRate`.
    pub(crate) period: crate::Rational,
    /// The first chunk's timestamp from raw `dwStart`.
    pub(crate) start: u32,
    /// The bitmap header's positive width and height.
    pub(crate) raster: (u32, u32),
}

/// The stream header of an AVI stream FFmpeg makes a stream of, and its `OpenDML` super index.
#[derive(Debug, Default)]
struct AviStream {
    /// `fccType`, `dwScale`, `dwRate`, `dwStart` and `dwLength`.
    kind: u32,
    scale: u32,
    rate: u32,
    start: u32,
    length: u32,
    /// Complete raw header bytes; missing fields must not become timing or crop declarations.
    header: Option<[u8; 56]>,
    /// The positive bitmap raster dimensions, when a complete bitmap header states them.
    raster: Option<(u32, u32)>,
    /// Where each standard index of the super index starts, and its size.
    indexes: Vec<(u64, u32)>,
}

/// What the header list of an AVI file holds that states the video's length.
#[derive(Debug, Default)]
struct AviHeaders {
    /// `dwMicroSecPerFrame`, `dwFlags` and `dwTotalFrames` of the main header.
    frame_period: Option<u32>,
    flags: Option<u32>,
    total_frames: Option<u32>,
    /// `dwTotalFrames` of the `OpenDML` header, which counts the frames of every RIFF list.
    odml_frames: Option<u32>,
    streams: Vec<AviStream>,
    /// Whether the chunks walked last belong to a stream in `streams`.
    in_stream: bool,
}

impl AviHeaders {
    /// Walks the chunks of `list` and the lists inside it.
    fn of(list: &[u8]) -> Self {
        let mut headers = Self::default();
        headers.walk(list);
        headers
    }

    /// Takes the chunks in the order of the file. What is left of the open lists waits in `open`
    /// and not on the call stack, which tens of thousands of lists inside one another would use
    /// up.
    fn walk(&mut self, list: &[u8]) {
        let mut open = vec![list];
        while let Some(chunks) = open.pop() {
            let (Some(id), Some(size)) = (chunks.get(0..4), le32(chunks, 4)) else {
                continue;
            };
            let size = usize::try_from(size).unwrap_or(usize::MAX);
            let body = chunks.get(8..).unwrap_or_default();
            let body = body.get(..size.min(body.len())).unwrap_or_default();
            let mut inside = None;
            match id {
                b"LIST" => inside = body.get(4..),
                b"avih" => {
                    self.frame_period = le32(body, 0);
                    self.flags = le32(body, 12);
                    self.total_frames = le32(body, 16);
                }
                b"dmlh" => self.odml_frames = le32(body, 0),
                b"strh" => self.stream_header(body),
                b"strf" if self.in_stream => {
                    if let Some(stream) = self.streams.last_mut() {
                        stream.raster = bitmap_raster(body);
                    }
                }
                b"indx" if self.in_stream => {
                    if let Some(stream) = self.streams.last_mut() {
                        stream.indexes = super_index(body);
                    }
                }
                _ => {}
            }
            // Chunks are padded to an even size.
            let next = 8usize.saturating_add(size).saturating_add(size % 2);
            open.extend(chunks.get(next..));
            open.extend(inside);
        }
    }

    fn stream_header(&mut self, body: &[u8]) {
        // FFmpeg makes no stream of a stream header of type `pads`.
        self.in_stream = body.get(0..4) != Some(b"pads");
        if self.in_stream {
            let field = |at| le32(body, at).unwrap_or(0);
            self.streams.push(AviStream {
                kind: field(0),
                scale: field(20),
                rate: field(24),
                start: field(28),
                length: field(32),
                header: body.get(..56).and_then(|bytes| bytes.try_into().ok()),
                raster: None,
                indexes: Vec::new(),
            });
        }
    }

    fn presentation(&self, stream: usize) -> Option<AviPresentation> {
        let video = self.streams.get(stream)?;
        let header = video.header?;
        let (width, height) = video.raster?;
        if header.get(..4) != Some(b"vids") || video.scale == 0 || video.rate == 0 {
            return None;
        }
        // One sample per chunk. Do not inherit FFmpeg's override of a nonzero video sample size.
        if le32(&header, 44)? != 0 {
            return None;
        }
        // FFmpeg clamps later origins to zero. Such a decoded clock does not retain dwStart.
        if u64::from(video.start) * u64::from(video.scale)
            > AVI_LATEST_START_SECONDS * u64::from(video.rate)
        {
            return None;
        }
        let rectangle = header.get(48..56)?;
        if rectangle != [0; 8] {
            let full = [
                0i16,
                0,
                i16::try_from(width).ok()?,
                i16::try_from(height).ok()?,
            ];
            let full_bytes: Vec<u8> = full.into_iter().flat_map(i16::to_le_bytes).collect();
            if rectangle != full_bytes {
                return None;
            }
        }
        Some(AviPresentation {
            period: crate::Rational {
                numerator: video.scale,
                denominator: video.rate,
            },
            start: video.start,
            raster: (width, height),
        })
    }

    fn statement(&self, stream: usize, file_length: u64) -> Statement {
        /// `vids`, the type of a video stream.
        const VIDEO: u32 = u32::from_le_bytes(*b"vids");
        /// `AVIF_HASINDEX`: the file has an index, which a writer adds once it has written every
        /// chunk.
        const HAS_INDEX: u32 = 0x10;
        let Some(video) = self.streams.get(stream).filter(|video| video.kind == VIDEO) else {
            return Statement::Unchecked;
        };
        // The super index lists the standard index of each RIFF list, which a writer adds at the
        // end of that list.
        if let Some(&(at, size)) = video
            .indexes
            .iter()
            .find(|&&(at, size)| at.saturating_add(u64::from(size)) > file_length)
        {
            return Statement::Short(format!(
                "the AVI header places an index of {size} bytes of the video stream at byte {at}, \
                 and the file ends at byte {file_length}"
            ));
        }
        let indexed = self.flags.is_some_and(|flags| flags & HAS_INDEX != 0);
        let total = self.odml_frames.or(self.total_frames);
        let length = video.length;
        // A writer that cannot seek back leaves the index flag clear and the counts at 0 or at
        // a guess.
        if length == 0 || (!indexed && total != Some(length)) {
            return Statement::Unstated;
        }
        if !indexed || total != Some(length) {
            return Statement::Unchecked;
        }
        Statement::Chunks(u64::from(self.first_chunk(video)) + u64::from(length))
    }

    /// The decoding time of the first chunk of `video`, as `avi_read_header` sets it.
    fn first_chunk(&self, video: &AviStream) -> u32 {
        /// The frames per second FFmpeg falls back to where neither the stream header nor the
        /// main header states a rate.
        const FALLBACK_RATE: u64 = 25;
        let (scale, rate) = match (video.scale, video.rate, self.frame_period) {
            (scale, rate, _) if scale != 0 && rate != 0 => (u64::from(scale), u64::from(rate)),
            (_, _, Some(period)) if period != 0 => (u64::from(period), 1_000_000),
            _ => (1, FALLBACK_RATE),
        };
        if u64::from(video.start) > AVI_LATEST_START_SECONDS * rate / scale {
            0
        } else {
            video.start
        }
    }
}

/// A positive full raster from an AVI BITMAPINFOHEADER, excluding top-down DIB layouts.
fn bitmap_raster(body: &[u8]) -> Option<(u32, u32)> {
    let header_size = usize::try_from(le32(body, 0)?).ok()?;
    if header_size < 40 || body.len() < header_size {
        return None;
    }
    let width = i32::from_le_bytes(body.get(4..8)?.try_into().ok()?);
    let height = i32::from_le_bytes(body.get(8..12)?.try_into().ok()?);
    (width > 0 && height > 0).then_some((u32::try_from(width).ok()?, u32::try_from(height).ok()?))
}

/// The entries of an `OpenDML` super index (`AVISUPERINDEX`): where each standard index starts
/// and its size. Empty for an index of another kind.
fn super_index(body: &[u8]) -> Vec<(u64, u32)> {
    /// `AVI_INDEX_OF_INDEXES`, the type of a super index, and the size of its entries in 4-byte
    /// words.
    const INDEX_OF_INDEXES: u8 = 0;
    const WORDS_PER_ENTRY: u16 = 4;
    /// The bytes before the first entry, and the bytes of an entry.
    const HEADER: usize = 24;
    const ENTRY: usize = 16;
    let words = body
        .get(0..2)
        .map(|words| u16::from_le_bytes([words[0], words[1]]));
    if words != Some(WORDS_PER_ENTRY) || body.get(3) != Some(&INDEX_OF_INDEXES) {
        return Vec::new();
    }
    let in_use = le32(body, 4).map_or(0, |count| usize::try_from(count).unwrap_or(usize::MAX));
    body.get(HEADER..)
        .unwrap_or_default()
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .take(in_use)
        .filter_map(|entry| Some((le64(entry, 0)?, le32(entry, 8)?)))
        .collect()
}

/// IVF: the frame count at byte 24 of the file header, as `read_header` in FFmpeg's
/// `libavformat/ivfdec.c` reads it. A writer that cannot seek back leaves 0 there, or FFmpeg's
/// 0xFFFFFFFF.
fn ivf<R: Read + Seek>(
    file: &mut BufReader<R>,
    _length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    let header = bytes_at(file, 0, 32)?;
    if header.get(0..4) != Some(b"DKIF") {
        return Ok(Statement::Unchecked);
    }
    Ok(match le32(&header, 24) {
        Some(0 | u32::MAX) | None => Statement::Unstated,
        Some(frames) => Statement::IvfFrames(u64::from(frames)),
    })
}

/// FLV: the `filesize` of the `onMetaData` tag, which FFmpeg writes as a whole number. A writer
/// that cannot seek back leaves it out, or at 0.
fn flv(filesize: Option<&str>, length: Option<u64>) -> Statement {
    let (Some(stated), Some(length)) = (filesize.and_then(|size| size.parse::<u64>().ok()), length)
    else {
        return Statement::Unstated;
    };
    if stated == 0 {
        Statement::Unstated
    } else if length < stated {
        Statement::Short(format!(
            "the FLV metadata states a file of {stated} bytes, and the file has {length}"
        ))
    } else {
        Statement::Whole
    }
}

/// ASF: the data packets count of the File Properties Object, held against the whole packets
/// the Data Object has in the file. FFmpeg's reader skips the count (`asf_read_file_properties`
/// in `libavformat/asfdec_f.c`).
fn asf<R: Read + Seek>(
    file: &mut BufReader<R>,
    length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    let Some(properties) = asf::properties(file)? else {
        return Ok(Statement::Unchecked);
    };
    let packets = properties.packets;
    if properties.broadcast || packets == 0 || properties.packet_size.is_none() {
        return Ok(Statement::Unstated);
    }
    let Some(data) = properties.data_packets(file, length)? else {
        return Ok(Statement::Unchecked);
    };
    let whole = data.whole;
    Ok(if whole < packets {
        Statement::Short(format!(
            "the ASF header states {packets} data packets, and the file holds {whole}"
        ))
    } else {
        Statement::Whole
    })
}

/// Ogg: whether the last page of the video stream carries the end-of-stream flag, which every
/// writer sets on the last page of a stream (RFC 3533). FFmpeg's reader makes a stream of each
/// page that begins one (`ogg_read_page` in `libavformat/oggdec.c`), so the `stream`th of those
/// pages names the video stream's serial number. The pages are read one after the other, and
/// their bodies skipped.
fn ogg<R: Read + Seek>(
    file: &mut BufReader<R>,
    length: u64,
    stream: usize,
) -> io::Result<Statement> {
    /// The flags of a page that begins a stream and of the last page of a stream.
    const BEGINS: u8 = 0x02;
    const ENDS: u8 = 0x04;
    /// The bytes of a page header before its segment table.
    const PAGE_HEADER: usize = 27;
    let mut at = 0;
    let mut begun = 0;
    let mut serial = None;
    let mut last_flags = None;
    file.seek(SeekFrom::Start(0))?;
    let mut header = [0; PAGE_HEADER];
    let mut table = [0; 255];
    loop {
        match file.read_exact(&mut header) {
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => break,
            read => read?,
        }
        if header.get(0..4) != Some(b"OggS") {
            // A page FFmpeg would have to search for: leave the file to FFmpeg's reading.
            return Ok(Statement::Unchecked);
        }
        let flags = header[5];
        let page_serial = le32(&header, 14).unwrap_or(0);
        let table = &mut table[..usize::from(header[26])];
        match file.read_exact(table) {
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => break,
            read => read?,
        }
        let body: u64 = table.iter().map(|&lacing| u64::from(lacing)).sum();
        let end = at + (PAGE_HEADER + table.len()) as u64 + body;
        if end > length {
            // The page is cut short: it is not a page of the stream.
            break;
        }
        if flags & BEGINS != 0 {
            if begun == stream && serial.is_none() {
                serial = Some(page_serial);
            }
            begun += 1;
        }
        if serial == Some(page_serial) {
            last_flags = Some(flags);
        }
        file.seek_relative(i64::try_from(body).unwrap_or(i64::MAX))?;
        at = end;
    }
    Ok(match last_flags {
        None => Statement::Unchecked,
        Some(flags) if flags & ENDS != 0 => Statement::Whole,
        Some(_) => Statement::Short(
            "the last page of the video stream does not end the stream, as the last page of an \
             Ogg stream does"
                .to_owned(),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn read(times: &[(i64, i64)]) -> Reached {
        let mut read = Reached::default();
        for &(dts, pts) in times {
            read.packet(Some(dts), Some(pts));
        }
        read
    }

    /// A container's reading of bytes in memory.
    type Reading = fn(&mut BufReader<Cursor<Vec<u8>>>, u64, usize) -> io::Result<Statement>;

    /// The statement of `reading` for the bytes of `file`.
    fn stated(reading: Reading, file: Vec<u8>, stream: usize) -> Statement {
        let length = file.len() as u64;
        reading(&mut BufReader::new(Cursor::new(file)), length, stream).unwrap()
    }

    /// As deep as the header list of an AVI file has room for: a list in a list takes 12 bytes.
    #[test]
    fn avi_lists_inside_one_another_do_not_use_up_the_stack() {
        const LISTS: usize = (1 << 20) / 12;
        let mut list = Vec::new();
        for inside in (0..LISTS).rev() {
            list.extend_from_slice(b"LIST");
            let size = u32::try_from(4 + 12 * inside).expect("a size of 32 bits");
            list.extend_from_slice(&size.to_le_bytes());
            list.extend_from_slice(b"strl");
        }
        assert!(AviHeaders::of(&list).streams.is_empty());
    }

    /// A header after a list is read after what the list holds, however deep that is.
    #[test]
    fn avi_headers_are_read_in_the_order_of_the_file() {
        let chunk = |name: &[u8; 4], body: &[u8]| {
            let size = u32::try_from(body.len()).expect("a size of 32 bits");
            [name.as_slice(), &size.to_le_bytes(), body].concat()
        };
        let header = |kind: &[u8; 4]| chunk(b"strh", kind);
        let inner = chunk(b"LIST", &[b"strl".as_slice(), &header(b"auds")].concat());
        let outer = [
            b"strl".as_slice(),
            &header(b"vids"),
            &inner,
            &header(b"txts"),
        ]
        .concat();
        let list = [chunk(b"LIST", &outer), header(b"mids")].concat();
        let kinds: Vec<u32> = AviHeaders::of(&list)
            .streams
            .iter()
            .map(|stream| stream.kind)
            .collect();
        assert_eq!(
            kinds,
            [b"vids", b"auds", b"txts", b"mids"].map(|kind| u32::from_le_bytes(*kind))
        );
    }

    #[test]
    fn avi_chunks_must_reach_the_stated_length() {
        let half: Vec<_> = (0..28).map(|chunk| (chunk, chunk)).collect();
        assert_eq!(
            Statement::Chunks(50).falls_short(&read(&half)).as_deref(),
            Some(
                "the AVI header states an index and 50 frames of the video stream, and the file \
                 ends without the index after frame 28"
            )
        );
        let all: Vec<_> = (0..50).map(|chunk| (chunk, chunk)).collect();
        assert_eq!(Statement::Chunks(50).falls_short(&read(&all)), None);
        // Empty chunks count: the last chunk read is the 53rd.
        assert_eq!(
            Statement::Chunks(53).falls_short(&read(&[(0, 0), (52, 52)])),
            None
        );
    }

    #[test]
    fn an_ivf_header_past_the_span_of_the_times_by_at_most_a_step_is_a_duration() {
        // 50 frames 40 ticks apart span 1,960 ticks.
        let even: Vec<_> = (0..50).map(|frame| (frame * 40, frame * 40)).collect();
        assert_eq!(Statement::IvfFrames(50).falls_short(&read(&even)), None);
        assert_eq!(Statement::IvfFrames(2000).falls_short(&read(&even)), None);
        assert_eq!(
            Statement::IvfFrames(2001)
                .falls_short(&read(&even))
                .as_deref(),
            Some("the IVF header states 2001 frames, and the file holds 50")
        );
        // A tick a frame: the duration is the count of the frames read.
        let ticks: Vec<_> = (0..2).map(|frame| (frame, frame)).collect();
        assert_eq!(
            Statement::IvfFrames(3)
                .falls_short(&read(&ticks))
                .as_deref(),
            Some("the IVF header states 3 frames, and the file holds 2")
        );
        assert_eq!(
            Statement::IvfFrames(1960)
                .falls_short(&read(&even))
                .as_deref(),
            Some("the IVF header states 1960 frames, and the file holds 50")
        );
        assert_eq!(
            Statement::IvfFrames(52)
                .falls_short(&read(&even))
                .as_deref(),
            Some("the IVF header states 52 frames, and the file holds 50")
        );
        // Every second frame 15 ticks late: FFmpeg 6.0 wrote the span, 1,975, plus the last
        // frame's 40.
        let uneven: Vec<_> = (0..50)
            .map(|frame| (frame * 40, frame * 40 + 15 * (frame % 2)))
            .collect();
        assert_eq!(Statement::IvfFrames(2015).falls_short(&read(&uneven)), None);
    }

    /// An AVI header list with a main header, one stream header with the super index `indexes`,
    /// and, when given, an `OpenDML` header.
    fn avi_file(
        flags: u32,
        total: u32,
        (start, length): (u32, u32),
        odml: Option<u32>,
        indexes: &[(u64, u32)],
    ) -> Vec<u8> {
        let chunk = |id: &[u8; 4], body: Vec<u8>| {
            let mut bytes = id.to_vec();
            bytes.extend(u32::try_from(body.len()).unwrap().to_le_bytes());
            bytes.extend(body);
            bytes
        };
        let list = |kind: &[u8; 4], chunks: Vec<u8>| {
            let mut body = kind.to_vec();
            body.extend(chunks);
            chunk(b"LIST", body)
        };
        let mut avih = vec![0; 56];
        avih[12..16].copy_from_slice(&flags.to_le_bytes());
        avih[16..20].copy_from_slice(&total.to_le_bytes());
        let mut strh = vec![0; 56];
        strh[0..4].copy_from_slice(b"vids");
        strh[20..24].copy_from_slice(&1u32.to_le_bytes());
        strh[24..28].copy_from_slice(&25u32.to_le_bytes());
        strh[28..32].copy_from_slice(&start.to_le_bytes());
        strh[32..36].copy_from_slice(&length.to_le_bytes());
        let mut indx = vec![0; 24];
        indx[0..2].copy_from_slice(&4u16.to_le_bytes());
        indx[4..8].copy_from_slice(&u32::try_from(indexes.len()).unwrap().to_le_bytes());
        for &(at, size) in indexes {
            indx.extend(at.to_le_bytes());
            indx.extend(size.to_le_bytes());
            indx.extend(0u32.to_le_bytes());
        }
        let mut stream_list = chunk(b"strh", strh);
        stream_list.extend(chunk(b"indx", indx));
        let mut hdrl = chunk(b"avih", avih);
        hdrl.extend(list(b"strl", stream_list));
        if let Some(frames) = odml {
            hdrl.extend(list(b"odml", chunk(b"dmlh", frames.to_le_bytes().to_vec())));
        }
        let mut file = b"RIFF\0\0\0\0AVI ".to_vec();
        file.extend(list(b"hdrl", hdrl));
        // Room for the indexes the tests place.
        file.resize(4096, 0);
        file
    }

    fn avi_statement(file: Vec<u8>) -> Statement {
        stated(avi, file, 0)
    }

    /// Literal video headers describe 100 by 64 pictures at 25 Hz, beginning at tick 7.
    fn presentation_headers() -> Vec<u8> {
        let mut header = vec![0; 56];
        header[..4].copy_from_slice(b"vids");
        header[20..24].copy_from_slice(&1u32.to_le_bytes());
        header[24..28].copy_from_slice(&25u32.to_le_bytes());
        header[28..32].copy_from_slice(&7u32.to_le_bytes());
        header[32..36].copy_from_slice(&25u32.to_le_bytes());
        header[52..54].copy_from_slice(&100i16.to_le_bytes());
        header[54..56].copy_from_slice(&64i16.to_le_bytes());
        let mut bitmap = vec![0; 40];
        bitmap[..4].copy_from_slice(&40u32.to_le_bytes());
        bitmap[4..8].copy_from_slice(&100i32.to_le_bytes());
        bitmap[8..12].copy_from_slice(&64i32.to_le_bytes());
        let mut bytes = b"strh".to_vec();
        bytes.extend(56u32.to_le_bytes());
        bytes.extend(header);
        bytes.extend(b"strf");
        bytes.extend(40u32.to_le_bytes());
        bytes.extend(bitmap);
        bytes
    }

    #[test]
    fn avi_presentation_uses_the_selected_streams_declared_period_and_raster() {
        let mut headers = b"strh".to_vec();
        headers.extend(56u32.to_le_bytes());
        let mut audio = vec![0; 56];
        audio[..4].copy_from_slice(b"auds");
        headers.extend(audio);
        headers.extend(b"strh");
        headers.extend(56u32.to_le_bytes());
        let mut padding = vec![0; 56];
        padding[..4].copy_from_slice(b"pads");
        headers.extend(padding);
        headers.extend(presentation_headers());
        let read = AviHeaders::of(&headers);
        assert_eq!(read.presentation(0), None);
        assert_eq!(
            read.presentation(1),
            Some(AviPresentation {
                period: crate::Rational {
                    numerator: 1,
                    denominator: 25
                },
                start: 7,
                raster: (100, 64),
            })
        );
        assert_eq!(read.presentation(2), None);
    }

    #[test]
    fn avi_presentation_does_not_inherit_timing_or_raster_fallbacks() {
        // Offsets below include the eight-byte strh chunk header.
        for (offset, value) in [
            (28, 0u32),   // dwScale
            (32, 0),      // dwRate
            (36, 90_001), // dwStart that FFmpeg clamps to zero at 25 Hz
            (52, 1),      // multiple bytes per sample instead of one sample per chunk
            (56, 1),      // rcFrame.left
            (60, 99),     // rcFrame.right
            (76, 0),      // bitmap width
            (80, 0),      // bitmap height
        ] {
            let mut bytes = presentation_headers();
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(
                AviHeaders::of(&bytes).presentation(0),
                None,
                "offset {offset}"
            );
        }
        let bytes = presentation_headers();
        // A stream header with no raster, and a header ending before dwStart.
        assert_eq!(AviHeaders::of(&bytes[..64]).presentation(0), None);
        let mut short = bytes[..36].to_vec();
        short[4..8].copy_from_slice(&28u32.to_le_bytes());
        assert_eq!(AviHeaders::of(&short).presentation(0), None);
    }

    #[test]
    fn avi_presentation_keeps_equivalent_periods_and_unclamped_origins() {
        let mut bytes = presentation_headers();
        bytes[28..32].copy_from_slice(&2u32.to_le_bytes());
        bytes[32..36].copy_from_slice(&50u32.to_le_bytes());
        bytes[36..40].copy_from_slice(&90_000u32.to_le_bytes());
        // An all-zero rectangle names the whole raster too.
        bytes[56..64].fill(0);
        assert_eq!(
            AviHeaders::of(&bytes).presentation(0),
            Some(AviPresentation {
                period: crate::Rational {
                    numerator: 2,
                    denominator: 50
                },
                start: 90_000,
                raster: (100, 64),
            })
        );
    }

    #[test]
    fn an_empty_avi_rectangle_does_not_limit_the_bitmap_to_signed_sixteen_bits() {
        let mut bytes = presentation_headers();
        bytes[56..64].fill(0);
        bytes[76..80].copy_from_slice(&32_768i32.to_le_bytes());
        assert_eq!(
            AviHeaders::of(&bytes).presentation(0).unwrap().raster,
            (32_768, 64)
        );
    }

    #[test]
    fn an_avi_file_states_its_length_where_it_has_an_index_and_the_counts_agree() {
        let statement =
            |flags, total, chunks, odml| avi_statement(avi_file(flags, total, chunks, odml, &[]));
        assert_eq!(statement(0x910, 50, (0, 50), None), Statement::Chunks(50));
        assert_eq!(statement(0x10, 50, (2, 50), None), Statement::Chunks(52));
        // FFmpeg starts a stream that states a start past an hour at 0.
        assert_eq!(
            statement(0x10, 50, (90_001, 50), None),
            Statement::Chunks(50)
        );
        // `OpenDML`: the main header counts the first RIFF list alone.
        assert_eq!(
            statement(0x10, 172, (0, 180), Some(180)),
            Statement::Chunks(180)
        );
        // Written to a pipe: no index flag, a guess or 0 for the counts.
        assert_eq!(
            statement(0x900, 0, (0, 0x4000_0000), None),
            Statement::Unstated
        );
        assert_eq!(statement(0, 0, (0, 0), Some(0)), Statement::Unstated);
        // Counts that disagree, or no index with counts that agree, state nothing seizurecheck
        // holds the file against, but they are no pipe's either.
        assert_eq!(statement(0x10, 49, (0, 50), None), Statement::Unchecked);
        assert_eq!(statement(0, 50, (0, 50), None), Statement::Unchecked);
    }

    #[test]
    fn an_avi_super_index_must_point_inside_the_file() {
        let indexed =
            |indexes: &[(u64, u32)]| avi_statement(avi_file(0x10, 50, (0, 50), None, indexes));
        assert_eq!(indexed(&[(1000, 96), (4000, 96)]), Statement::Chunks(50));
        assert_eq!(
            indexed(&[(1000, 96), (4000, 97)]),
            Statement::Short(
                "the AVI header places an index of 97 bytes of the video stream at byte 4000, and \
                 the file ends at byte 4096"
                    .to_owned()
            )
        );
    }

    #[test]
    fn an_ivf_header_without_a_count_states_no_length() {
        let header = |count: u32| {
            let mut bytes = b"DKIF".to_vec();
            bytes.resize(32, 0);
            bytes[24..28].copy_from_slice(&count.to_le_bytes());
            stated(ivf, bytes, 0)
        };
        assert_eq!(header(50), Statement::IvfFrames(50));
        assert_eq!(header(0), Statement::Unstated);
        assert_eq!(header(u32::MAX), Statement::Unstated);
    }

    #[test]
    fn an_flv_file_shorter_than_its_stated_size_is_cut() {
        assert_eq!(flv(Some("1000"), Some(1000)), Statement::Whole);
        assert_eq!(
            flv(Some("1000"), Some(999)),
            Statement::Short(
                "the FLV metadata states a file of 1000 bytes, and the file has 999".to_owned()
            )
        );
        assert_eq!(flv(Some("0"), Some(600)), Statement::Unstated);
        assert_eq!(flv(None, Some(600)), Statement::Unstated);
    }

    /// An ASF file with a header object, a File Properties Object stating `packets` packets of
    /// 100 bytes with `flags`, and a Data Object that holds `held` of them.
    fn asf_file(packets: u64, flags: u32, held: u64) -> Vec<u8> {
        const PROPERTIES: u64 = 104;
        let mut properties = asf::FILE_PROPERTIES.to_vec();
        properties.extend(PROPERTIES.to_le_bytes());
        properties.resize(56, 0);
        properties.extend(packets.to_le_bytes());
        properties.resize(88, 0);
        properties.extend(flags.to_le_bytes());
        properties.extend(100u32.to_le_bytes());
        properties.extend(100u32.to_le_bytes());
        properties.resize(104, 0);
        let mut file = asf::HEADER.to_vec();
        file.extend((30 + PROPERTIES).to_le_bytes());
        file.extend([1, 0, 0, 0, 1, 2]);
        file.extend(properties);
        file.extend(asf::DATA);
        file.extend((50 + packets * 100).to_le_bytes());
        file.resize(file.len() + 26, 0);
        file.resize(file.len() + usize::try_from(held * 100).unwrap(), 0);
        file
    }

    #[test]
    fn an_asf_file_must_hold_the_packets_its_header_counts() {
        /// The flags of a file that can be searched, and of one written as it was sent.
        const SEEKABLE: u32 = 2;
        const BROADCAST: u32 = 1;
        assert_eq!(stated(asf, asf_file(3, SEEKABLE, 3), 0), Statement::Whole);
        assert_eq!(
            stated(asf, asf_file(3, SEEKABLE, 2), 0),
            Statement::Short(
                "the ASF header states 3 data packets, and the file holds 2".to_owned()
            )
        );
        assert_eq!(
            stated(asf, asf_file(3, BROADCAST, 2), 0),
            Statement::Unstated
        );
        assert_eq!(
            stated(asf, asf_file(0, SEEKABLE, 2), 0),
            Statement::Unstated
        );
    }

    /// An Ogg page of `serial` with `flags` and a body of `body` bytes.
    fn page(flags: u8, serial: u32, body: u8) -> Vec<u8> {
        let mut bytes = b"OggS\0".to_vec();
        bytes.push(flags);
        bytes.extend([0; 8]);
        bytes.extend(serial.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.push(1);
        bytes.push(body);
        bytes.extend(std::iter::repeat_n(0, usize::from(body)));
        bytes
    }

    #[test]
    fn the_video_stream_of_an_ogg_file_must_end_on_its_last_page() {
        let audio_last = [
            page(2, 7, 3),
            page(2, 9, 3),
            page(0, 7, 5),
            page(4, 7, 1),
            page(0, 9, 4),
        ]
        .concat();
        // The second stream's last page lacks the flag; the first stream's has it.
        assert_eq!(stated(ogg, audio_last.clone(), 0), Statement::Whole);
        assert!(matches!(stated(ogg, audio_last, 1), Statement::Short(_)));
        // A last page cut short is no page.
        let mut cut = [page(2, 7, 3), page(0, 7, 5), page(4, 7, 9)].concat();
        cut.truncate(cut.len() - 4);
        assert!(matches!(stated(ogg, cut, 0), Statement::Short(_)));
        // Bytes between pages: FFmpeg searches for the next page, and seizurecheck leaves it to it.
        let mut gap = page(2, 7, 3);
        gap.push(0);
        gap.extend(page(4, 7, 3));
        assert_eq!(stated(ogg, gap, 0), Statement::Unchecked);
    }
}
