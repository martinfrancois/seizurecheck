//! What a container states about the length of its video, and whether the file falls short of
//! it.
//!
//! A file cut at a packet boundary decodes without an error. Where the container states how many
//! frames, packets or bytes the whole file has, or marks the end of the video stream, the file
//! shows the cut itself, and psecheck refuses it as damaged once it has read every frame the file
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
//!
//! An AVI, IVF, FLV or ASF file whose writer left the statement out, as one that writes to a pipe
//! does, states no length, and the report says so. Each container's reading is a function of its
//! own. Why:
//! `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

/// FFmpeg's names for the containers this module reads.
const AVI: &str = "avi";
const IVF: &str = "ivf";
const FLV: &str = "flv";
const ASF: &str = "asf";
const OGG: &str = "ogg";

/// What a container states that the file's end is held against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Statement {
    /// The container is not one of those above, states what it states elsewhere, or states
    /// something psecheck does not hold the file against. An MP4 or a Matroska file shows a cut
    /// through its index or the size of its segment.
    Unchecked,
    /// The file states no length that a cut falls short of.
    Unstated,
    /// The whole file was there when it opened: what it states was checked then.
    Whole,
    /// The file falls short of what its container states, for the reason given.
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
    /// The largest step between two presentation times one after the other.
    largest_step: Option<i64>,
}

impl Reached {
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
            self.last_pts = Some(pts);
        }
    }
}

impl Statement {
    /// Whether the report says that the file states no length.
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
        ASF => asf,
        OGG => ogg,
        FLV => {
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
    // A file psecheck cannot read again here gets FFmpeg's reading alone.
    match read().unwrap_or(Statement::Unchecked) {
        // FFmpeg checks at open that the file holds every chunk the index lists. Chunks without
        // data after the last frame count towards `dwLength` and give no packet, so the frames
        // read need not reach it.
        Statement::Chunks(_) if index_found => Statement::Whole,
        stated => stated,
    }
}

/// Reads a little-endian number of 4 bytes at `at` in `bytes`.
fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(field.try_into().ok()?))
}

/// Reads a little-endian number of 8 bytes at `at` in `bytes`.
fn le64(bytes: &[u8], at: usize) -> Option<u64> {
    let field = bytes.get(at..at + 8)?;
    Some(u64::from_le_bytes(field.try_into().ok()?))
}

/// Reads `length` bytes at `at`, fewer where the file ends first.
fn bytes_at<R: Read + Seek>(file: &mut R, at: u64, length: usize) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::with_capacity(length);
    file.take(length as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// AVI: the stream header and the `OpenDML` super index of the `stream`th stream, the main
/// header and the `OpenDML` header, as `avi_read_header` in FFmpeg's `libavformat/avidec.c` finds
/// them in the list `hdrl`.
fn avi<R: Read + Seek>(
    file: &mut BufReader<R>,
    length: u64,
    stream: usize,
) -> io::Result<Statement> {
    /// The most bytes of the header list read: its stream headers and the `OpenDML` super
    /// indexes come long before this.
    const MOST_HEADER_BYTES: usize = 1 << 20;
    let start = bytes_at(file, 0, 24)?;
    if start.get(0..4) != Some(b"RIFF") || start.get(12..16) != Some(b"LIST") {
        return Ok(Statement::Unchecked);
    }
    let Some(list_length) = le32(&start, 16) else {
        return Ok(Statement::Unchecked);
    };
    if start.get(20..24) != Some(b"hdrl") {
        return Ok(Statement::Unchecked);
    }
    let list_length = usize::try_from(list_length)
        .unwrap_or(usize::MAX)
        .min(MOST_HEADER_BYTES);
    let list = bytes_at(file, 24, list_length.saturating_sub(4))?;
    Ok(AviHeaders::of(&list).statement(stream, length))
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

    fn walk(&mut self, mut chunks: &[u8]) {
        while let (Some(id), Some(size)) = (chunks.get(0..4), le32(chunks, 4)) {
            let size = usize::try_from(size).unwrap_or(usize::MAX);
            let body = chunks.get(8..).unwrap_or_default();
            let body = body.get(..size.min(body.len())).unwrap_or_default();
            match id {
                b"LIST" => self.walk(body.get(4..).unwrap_or_default()),
                b"avih" => {
                    self.frame_period = le32(body, 0);
                    self.flags = le32(body, 12);
                    self.total_frames = le32(body, 16);
                }
                b"dmlh" => self.odml_frames = le32(body, 0),
                b"strh" => self.stream_header(body),
                b"indx" if self.in_stream => {
                    if let Some(stream) = self.streams.last_mut() {
                        stream.indexes = super_index(body);
                    }
                }
                _ => {}
            }
            // Chunks are padded to an even size.
            let next = 8usize.saturating_add(size).saturating_add(size % 2);
            chunks = chunks.get(next..).unwrap_or_default();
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
                indexes: Vec::new(),
            });
        }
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
        /// The latest start, in seconds, FFmpeg takes from a stream header: it starts a later one
        /// at 0.
        const LATEST_START_SECONDS: u64 = 3600;
        /// The frames per second FFmpeg falls back to where neither the stream header nor the
        /// main header states a rate.
        const FALLBACK_RATE: u64 = 25;
        let (scale, rate) = match (video.scale, video.rate, self.frame_period) {
            (scale, rate, _) if scale != 0 && rate != 0 => (u64::from(scale), u64::from(rate)),
            (_, _, Some(period)) if period != 0 => (u64::from(period), 1_000_000),
            _ => (1, FALLBACK_RATE),
        };
        if u64::from(video.start) > LATEST_START_SECONDS * rate / scale {
            0
        } else {
            video.start
        }
    }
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

/// The GUIDs of the ASF objects read, as the bytes the file stores.
const ASF_HEADER: [u8; 16] = guid(
    0x75B2_2630,
    0x668E,
    0x11CF,
    [0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C],
);
const ASF_FILE_PROPERTIES: [u8; 16] = guid(
    0x8CAB_DCA1,
    0xA947,
    0x11CF,
    [0x8E, 0xE4, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65],
);
const ASF_DATA: [u8; 16] = guid(
    0x75B2_2636,
    0x668E,
    0x11CF,
    [0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C],
);

/// A GUID as ASF stores it: the first three fields little-endian.
const fn guid(first: u32, second: u16, third: u16, rest: [u8; 8]) -> [u8; 16] {
    let first = first.to_le_bytes();
    let second = second.to_le_bytes();
    let third = third.to_le_bytes();
    let mut bytes = [0; 16];
    let mut at = 0;
    while at < 16 {
        bytes[at] = match at {
            0..4 => first[at],
            4..6 => second[at - 4],
            6..8 => third[at - 6],
            _ => rest[at - 8],
        };
        at += 1;
    }
    bytes
}

/// ASF: the data packets count of the File Properties Object, held against the whole packets
/// the Data Object has in the file. FFmpeg's reader skips the count (`asf_read_file_properties`
/// in `libavformat/asfdec_f.c`).
fn asf<R: Read + Seek>(
    file: &mut BufReader<R>,
    length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    /// The flag of a file written as it was sent, whose counts are 0.
    const BROADCAST: u32 = 1;
    /// The most bytes of the header object read.
    const MOST_HEADER_BYTES: u64 = 1 << 20;
    /// The bytes of the Data Object before its first packet: GUID, size, file ID, packet count
    /// and 2 reserved bytes.
    const DATA_HEADER: u64 = 50;
    let start = bytes_at(file, 0, 30)?;
    if start.get(0..16) != Some(&ASF_HEADER[..]) {
        return Ok(Statement::Unchecked);
    }
    let Some(header_size) = le64(&start, 16).filter(|&size| size <= MOST_HEADER_BYTES) else {
        return Ok(Statement::Unchecked);
    };
    let header = bytes_at(file, 0, usize::try_from(header_size).unwrap_or(0))?;
    let mut objects = header.get(30..).unwrap_or_default();
    let mut properties = None;
    while let (Some(id), Some(size)) = (objects.get(0..16), le64(objects, 16)) {
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        if id == ASF_FILE_PROPERTIES {
            properties = objects.get(..size.min(objects.len()));
        }
        if size < 24 {
            break;
        }
        objects = objects.get(size..).unwrap_or_default();
    }
    let Some(properties) = properties else {
        return Ok(Statement::Unchecked);
    };
    // After the GUID and the size: file ID, file size, creation date, packets count, play
    // and send duration, preroll, flags, smallest and largest packet size.
    let (Some(packets), Some(flags), Some(smallest), Some(largest)) = (
        le64(properties, 56),
        le32(properties, 88),
        le32(properties, 92),
        le32(properties, 96),
    ) else {
        return Ok(Statement::Unchecked);
    };
    if flags & BROADCAST != 0 || packets == 0 || smallest == 0 || smallest != largest {
        return Ok(Statement::Unstated);
    }
    let data = bytes_at(file, header_size, 24)?;
    if data.get(0..16) != Some(&ASF_DATA[..]) {
        return Ok(Statement::Unchecked);
    }
    let first_packet = header_size + DATA_HEADER;
    let data_end = le64(&data, 16)
        .filter(|&size| size >= DATA_HEADER)
        .map_or(length, |size| (header_size + size).min(length));
    let whole = data_end.saturating_sub(first_packet) / u64::from(smallest);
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
        // Counts that disagree, or no index with counts that agree, state nothing psecheck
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
        let mut properties = ASF_FILE_PROPERTIES.to_vec();
        properties.extend(PROPERTIES.to_le_bytes());
        properties.resize(56, 0);
        properties.extend(packets.to_le_bytes());
        properties.resize(88, 0);
        properties.extend(flags.to_le_bytes());
        properties.extend(100u32.to_le_bytes());
        properties.extend(100u32.to_le_bytes());
        properties.resize(104, 0);
        let mut file = ASF_HEADER.to_vec();
        file.extend((30 + PROPERTIES).to_le_bytes());
        file.extend([1, 0, 0, 0, 1, 2]);
        file.extend(properties);
        file.extend(ASF_DATA);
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
        // Bytes between pages: FFmpeg searches for the next page, and psecheck leaves it to it.
        let mut gap = page(2, 7, 3);
        gap.push(0);
        gap.extend(page(4, 7, 3));
        assert_eq!(stated(ogg, gap, 0), Statement::Unchecked);
    }
}
