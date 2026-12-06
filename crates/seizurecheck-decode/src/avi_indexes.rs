//! The indexes of an AVI file as VLC reads them, to check that a reader that goes by them takes
//! the chunks of the video FFmpeg takes.
//!
//! An AVI file can list its chunks twice: in `idx1`, after the chunks, and in the OpenDML index,
//! whose part `indx` in the header of a stream lists the stream's chunks or points at the parts
//! that do. FFmpeg reads the OpenDML index when the file has one and then ignores `idx1`
//! (`read_odml_index` and `avi_load_index` in `libavformat/avidec.c` at FFmpeg 9.0.2). VLC goes
//! by the index with more entries for the stream, by `idx1` when they have as many, and does not
//! load `idx1` in a file with a second `RIFF` chunk `AVIX` (`AVI_IndexLoad` in
//! `modules/demux/avi/avi.c` at VLC 3.0.21). A reader that knows only `idx1` goes by it. VLC
//! reads each chunk an index lists with the length the index gives, and never looks at the length
//! the chunk stores. Once the index of a stream has run out, VLC reads on through the file from
//! the last chunk any index lists, and shows each chunk of the stream it finds, where FFmpeg,
//! reading in the order of its index, stops. VLC also numbers only the streams it keeps. From
//! input they cannot seek in, such as a pipe, FFmpeg and VLC load no index and read the chunks in
//! the order they are stored.
//!
//! The offsets of `idx1` count from the tag `movi`, or in some files from the start of the file,
//! and each reader guesses which. FFmpeg lines the first entry up with the first chunk stored
//! after the tag `movi` (`avi_read_idx1`). VLC counts from the tag `movi` unless the first chunk
//! listed is then not one of a stream, or the last one ends after the chunks
//! (`AVI_IndexFind_idx1`). Why seizurecheck refuses a file where the readers part:
//! `docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// The length of a chunk's header: its name and the length of its data.
const CHUNK_HEADER_LENGTH: u64 = 8;

/// The length of the type that starts the data of a `RIFF` or `LIST` chunk.
const LIST_TYPE_LENGTH: u64 = 4;
/// How many lists inside one another inside the list `movi` the walk for contradictions follows.
/// A writer puts the chunks of a frame in a list `rec ` inside `movi`, and nothing deeper.
const DEEPEST_LISTS: usize = 16;

/// VLC leaves out a chunk whose header and data, rounded up to an even length, take more bytes
/// than this (`AVI_READCHUNK_ENTER` in `modules/demux/avi/libavi.c`).
const LONGEST_CHUNK_VLC_READS: u64 = 100_000_000;

/// How many bytes VLC looks at to read the header of a chunk as it reads on through the file, so
/// that it also has the type of a list (`AVI_PacketGetHeader` in `modules/demux/avi/avi.c`).
const VLC_PACKET_PEEK_LENGTH: u64 = 16;

/// VLC stops reading on at a chunk longer than this (`AVI_PacketNext`).
const LONGEST_CHUNK_VLC_PASSES_OVER: u32 = u32::MAX - 9;

/// Where the scale and the rate of a stream start in its header `strh`, and how long a header VLC
/// reads is (`AVI_ChunkRead_strh` in `modules/demux/avi/libavi.c`).
const STRH_SCALE_AT: usize = 20;
const STRH_RATE_AT: usize = 24;
const STRH_LENGTH_VLC_READS: usize = 48;

/// The length of the part of a change of palette before its entries, and of each entry, as
/// FFmpeg reads them (`avi_sync` in `avidec.c`).
const PALETTE_CHANGE_HEADER_LENGTH: u32 = 4;
const PALETTE_ENTRY_LENGTH: u32 = 4;

/// Where the compression starts in the format `strf` of a video stream, a `BITMAPINFOHEADER`.
const STRF_COMPRESSION_AT: usize = 16;

/// The length of an entry of `idx1`: the name of a chunk, flags, where the chunk starts and the
/// length of its data.
const IDX1_ENTRY_LENGTH: usize = 16;

/// How many of the first entries of `idx1` VLC looks at to find where their offsets count from.
const IDX1_ENTRIES_VLC_LOOKS_AT: usize = 100;

/// `bIndexType` of an OpenDML index that points at other parts, and of one that lists chunks.
const INDEX_OF_INDEXES: u8 = 0;
const INDEX_OF_CHUNKS: u8 = 1;

/// `bIndexSubType` of an OpenDML index of chunks that lists frames, and of one that lists each
/// frame's two fields.
const INDEX_OF_FRAMES: u8 = 0;
const INDEX_OF_FIELDS: u8 = 1;

/// Where the entries of a part of the OpenDML index start in its data.
const OPEN_DML_ENTRIES_START: usize = 24;

/// The length of an entry of the OpenDML index: one that lists a chunk, one that lists a chunk
/// and where its second field starts, and one that points at another part.
const CHUNK_ENTRY_LENGTH: usize = 8;
const FIELDS_ENTRY_LENGTH: usize = 12;
const PART_ENTRY_LENGTH: usize = 16;

/// The bit of the length in an entry of the OpenDML index that marks a frame other frames have
/// to be decoded before.
const NOT_A_KEY_FRAME: u32 = 0x8000_0000;

/// An entry of an index: where the chunk it lists starts, at its name, in bytes from the start of
/// the file, and the length of the chunk's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    start: u64,
    length: u32,
}

/// The chunks the indexes of an AVI file list for one stream, as VLC reads them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Indexes {
    /// The entries of `idx1` for the stream. `None` for a file without `idx1`.
    idx1: Option<Vec<Entry>>,
    /// The entries of the stream's OpenDML index. `None` for a stream without one.
    open_dml: Option<Vec<Entry>>,
    /// Where the first `RIFF` chunk ends. The chunks `idx1` lists are all inside it.
    first_riff_end: u64,
    /// The entries of the index VLC goes by for the stream: of the two it loads, the one with
    /// more entries, `idx1` when they have as many. VLC does not load `idx1` in a file with a
    /// second `RIFF` chunk `AVIX`.
    vlc: Vec<Entry>,
    /// What the stream headers and the stored chunks show where VLC takes other chunks of the
    /// stream than FFmpeg: a stream before it that VLC leaves out, a chunk of another length than
    /// the index VLC goes by gives, that index listing chunks of other streams and none of the
    /// stream, or a chunk of the stream VLC finds as it reads on past the index. `None` where
    /// they show nothing.
    found_in_the_file: Option<Disagreement>,
    /// What the chunks of the stream in the order they are stored show where they are not those
    /// the index VLC goes by lists, in its order: `StoredOrder` or `UnknownChunk`. `None` where
    /// they are, and in a file without an index.
    in_stored_order: Option<Disagreement>,
    /// Whether FFmpeg, reading the chunks in the order they are stored, can take a chunk from the
    /// file that it searches from a pipe, where it holds a chunk against the size the header
    /// `RIFF` gives. Also in a file without an index.
    read_otherwise_from_a_pipe: bool,
}

/// How readers of an AVI file part on which chunks are the video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Disagreement {
    /// VLC leaves out a stream before the stream, so it numbers the stream otherwise.
    StreamNumbers,
    /// The index VLC goes by lists chunks of other streams and none of the stream.
    NoneListed,
    /// `idx1` and the OpenDML index list different chunks for the stream.
    TwoIndexes,
    /// The index VLC goes by gives a chunk of the stream another length than the chunk stores.
    Lengths,
    /// VLC, reading on past the index, finds a chunk of the stream.
    StoredAfterTheIndex,
    /// The chunks of the stream, in the order they are stored, are not those the index VLC goes
    /// by lists, in its order.
    StoredOrder,
    /// Among the chunks stored from the list `movi` on is one that a reader that reads them in
    /// order does not pass over by its length.
    UnknownChunk,
    /// A stored chunk is longer than the size the header `RIFF` gives the file, or can be where
    /// FFmpeg searches byte by byte, so FFmpeg reading the chunks in the order they are stored
    /// takes it from the file and searches it for other chunks from a pipe.
    RiffSize,
    /// FFmpeg's index lists other chunks for the stream than the index VLC goes by.
    FfmpegAndVlc,
}

impl fmt::Display for Disagreement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::StreamNumbers => {
                "an AVI file with a stream before the video that VLC leaves out, so VLC takes \
                 other chunks for the video than FFmpeg"
            }
            Self::NoneListed => {
                "an AVI file whose index lists chunks of other streams and none of the video, so \
                 a reader that goes by the index and one that reads the chunks in the order they \
                 are stored show different pictures"
            }
            Self::TwoIndexes => {
                "an AVI file whose two indexes, idx1 and the OpenDML index, list different \
                 chunks of the video, so readers that go by one or the other show different \
                 pictures"
            }
            Self::Lengths => {
                "an AVI file whose index gives a chunk of the video another length than the chunk \
                 stores, so a reader that goes by the index shows other pictures"
            }
            Self::StoredAfterTheIndex => {
                "an AVI file that stores chunks of the video after the last one its index lists, \
                 so a reader that stops where the index ends and one that reads on show different \
                 pictures"
            }
            Self::StoredOrder => {
                "an AVI file that stores other chunks of the video than its index lists, or in \
                 another order, so a reader that reads the chunks in the order they are stored, \
                 as from a pipe, and one that goes by the index show different pictures"
            }
            Self::UnknownChunk => {
                "an AVI file with a chunk among its stored chunks that seizurecheck does not know, \
                 in which a reader that reads the chunks in the order they are stored, as from a \
                 pipe, can find other chunks of the video"
            }
            Self::RiffSize => {
                "an AVI file in which FFmpeg can take a chunk from the file that it searches for \
                 other chunks of the video from a pipe, a chunk longer than the size the RIFF \
                 header gives"
            }
            Self::FfmpegAndVlc => {
                "an AVI file whose index lists other chunks of the video as FFmpeg reads it \
                 than as VLC reads it, so the two show different pictures"
            }
        })
    }
}

impl Indexes {
    /// The indexes as they list the chunks, before the stream headers and the stored chunks are
    /// read. `vlc_loads_idx1` is false for a file in which VLC does not load `idx1`.
    fn as_listed(
        idx1: Option<Vec<Entry>>,
        open_dml: Option<Vec<Entry>>,
        first_riff_end: u64,
        vlc_loads_idx1: bool,
    ) -> Self {
        let idx1_for_vlc = idx1
            .as_deref()
            .filter(|_| vlc_loads_idx1)
            .unwrap_or_default();
        let open_dml_for_vlc = open_dml.as_deref().unwrap_or_default();
        let vlc = if open_dml_for_vlc.len() > idx1_for_vlc.len() {
            open_dml_for_vlc
        } else {
            idx1_for_vlc
        }
        .to_vec();
        Self {
            idx1,
            open_dml,
            first_riff_end,
            vlc,
            found_in_the_file: None,
            in_stored_order: None,
            read_otherwise_from_a_pipe: false,
        }
    }

    /// Fails where a reader can take other chunks of the stream than FFmpeg, whose index lists
    /// the chunks that start at the bytes `ffmpeg`.
    pub(crate) fn check(&self, ffmpeg: &[i64]) -> Result<(), Disagreement> {
        if let (Some(idx1), Some(open_dml)) = (&self.idx1, &self.open_dml) {
            let in_the_first_riff = open_dml
                .iter()
                .filter(|entry| entry.start < self.first_riff_end);
            if !in_the_first_riff.eq(idx1) {
                return Err(Disagreement::TwoIndexes);
            }
        }
        if let Some(found) = self.found_in_the_file {
            return Err(found);
        }
        // FFmpeg's index leaves out an empty chunk, as VLC shows nothing of one. It also leaves out
        // a chunk listed again right after itself (`avi_read_idx1` and `read_odml_index`), which
        // VLC reads twice, so such an index differs here.
        let with_data = self
            .vlc
            .iter()
            .filter(|entry| entry.length != 0)
            .map(|entry| i64::try_from(entry.start).ok());
        if !with_data.eq(ffmpeg.iter().map(|&start| Some(start))) {
            return Err(Disagreement::FfmpegAndVlc);
        }
        if let Some(found) = self.in_stored_order {
            return Err(found);
        }
        if self.read_otherwise_from_a_pipe {
            return Err(Disagreement::RiffSize);
        }
        Ok(())
    }
}

/// Reads the indexes of the stream with the number `stream` of the AVI file at `path`.
pub(crate) fn read(path: &Path, stream: usize) -> io::Result<Indexes> {
    Reader::open(path)?.indexes(stream)
}

/// Where the chunks stored in the list `movi` of the AVI file at `path` contradict the file, as
/// FFmpeg reads them in the order they are stored: a chunk FFmpeg searches byte by byte, which
/// is no chunk of a stream, a chunk `JUNK` that holds a whole chunk of a stream, which FFmpeg
/// passes over with it, a chunk, its header or the list the file ends inside, a list shorter
/// than its type, and a chunk that reaches past the end of its list. FFmpeg reads on past each
/// without an error, in words. `None` where the chunks show none of
/// these, and at a list FFmpeg does not read into or a change of palette it does not read whole,
/// where seizurecheck stops looking. Why:
/// `docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.
pub(crate) fn contradiction(path: &Path) -> io::Result<Option<String>> {
    Reader::open(path)?.contradiction()
}

/// That the file ends inside the chunk whose data starts at `data`, in words, or `None`. FFmpeg
/// marks the packet it reads from such a chunk as corrupt. Why:
/// `docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.
pub(crate) fn ends_inside_the_chunk_of(path: &Path, data: u64) -> io::Result<Option<String>> {
    Reader::open(path)?.ends_inside_the_chunk_of(data)
}

/// That FFmpeg, with `streams` streams, does not read `chunk` as a chunk of a stream, but
/// searches it byte by byte, in words.
fn not_read_as_a_chunk(chunk: &Chunk, streams: usize) -> String {
    let name = chunk.name.escape_ascii();
    match stream_number(chunk.name).filter(|&number| number < streams) {
        Some(number) => format!(
            "the AVI chunk at byte {} is named \"{name}\", which FFmpeg does not read as a chunk \
             of stream {number}",
            chunk.start
        ),
        None => format!(
            "the AVI chunk at byte {} is named \"{name}\", which names no stream of the file",
            chunk.start
        ),
    }
}

/// That `chunk` reaches past the end of `list`, the list it is in.
fn past_the_end(chunk: &Chunk, list: &Chunk) -> String {
    format!(
        "the AVI chunk at byte {} states {} bytes, which reach past the end of the list at byte \
         {}, which states {} bytes",
        chunk.start, chunk.length, list.start, list.length
    )
}

/// That the file, of `length` bytes, ends inside `chunk`, a chunk or a list of the kind `kind`.
fn ends_inside(kind: &str, chunk: &Chunk, length: u64) -> String {
    format!(
        "the file ends inside the {kind} at byte {}, which states {} bytes and has {}",
        chunk.start,
        chunk.length,
        length - chunk.data_start()
    )
}

/// A chunk of a RIFF file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chunk {
    /// Where the chunk starts, at its name.
    start: u64,
    name: [u8; 4],
    /// The length of its data.
    length: u32,
}

impl Chunk {
    /// The chunk at `start` whose header, its name and the length of its data, starts `bytes`.
    fn from_header(start: u64, bytes: &[u8]) -> Self {
        Self {
            start,
            name: array_at::<4>(bytes, 0),
            length: u32::from_le_bytes(array_at::<4>(bytes, 4)),
        }
    }

    fn data_start(&self) -> u64 {
        self.start + CHUNK_HEADER_LENGTH
    }

    fn end(&self) -> u64 {
        self.data_start() + u64::from(self.length)
    }

    /// Where the next chunk starts: a chunk of odd length has a byte of padding.
    fn next(&self) -> u64 {
        self.end() + u64::from(self.length & 1)
    }
}

/// A chunk as VLC reads on through the file, with the four bytes after its header, which are
/// the type of a list.
struct Packet {
    chunk: Chunk,
    kind: [u8; 4],
}

impl Packet {
    /// Where VLC reads on: into the lists `movi` and `rec ` and into a `RIFF` chunk `AVIX` with
    /// the list `movi` that VLC takes to start it, whatever their length, and past any other
    /// chunk. `None` where VLC stops: at another chunk too long for it to pass over
    /// (`AVI_PacketNext` in `avi.c`).
    fn next(&self) -> Option<u64> {
        let list_header = CHUNK_HEADER_LENGTH + LIST_TYPE_LENGTH;
        match (&self.chunk.name, &self.kind) {
            (b"LIST", b"movi" | b"rec ") => Some(self.chunk.start + list_header),
            (b"RIFF", b"AVIX") => Some(self.chunk.start + 2 * list_header),
            _ => (self.chunk.length <= LONGEST_CHUNK_VLC_PASSES_OVER).then(|| self.chunk.next()),
        }
    }
}

/// What VLC takes a stream for, from the type in its header and the format of a video stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Video,
    Audio,
    Subtitles,
}

/// What VLC takes a chunk for from the two letters after its number (`AVI_ParseStreamHeader` in
/// `avi.c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    Of(Kind),
    /// A change of palette, which VLC passes over.
    Palette,
    /// Letters VLC does not know.
    Unknown,
}

/// An entry of `idx1` with the name of the chunk it lists.
#[derive(Clone, Copy, Debug)]
struct NamedEntry {
    name: [u8; 4],
    entry: Entry,
}

/// An entry of `idx1`.
#[derive(Clone, Copy, Debug)]
struct Idx1Entry {
    name: [u8; 4],
    offset: u32,
    length: u32,
}

struct Reader<R> {
    file: BufReader<R>,
    /// Where the next byte read comes from.
    position: u64,
    length: u64,
}

impl Reader<File> {
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = BufReader::new(File::open(path)?);
        let length = file.seek(SeekFrom::End(0))?;
        Ok(Self {
            file,
            position: length,
            length,
        })
    }
}

impl<R: Read + Seek> Reader<R> {
    /// The indexes of the stream with the number `stream`.
    fn indexes(&mut self, stream: usize) -> io::Result<Indexes> {
        let Some(riff) = self.chunk(0)?.filter(|chunk| &chunk.name == b"RIFF") else {
            return Ok(Indexes::as_listed(None, None, 0, true));
        };
        let first_riff_end = riff.end().min(self.length);
        let (mut header, mut movi, mut idx1) = (None, None, None);
        for chunk in self.chunks(riff.data_start() + LIST_TYPE_LENGTH, first_riff_end)? {
            match (&chunk.name, self.list_type(&chunk)?.as_ref()) {
                (b"LIST", Some(b"hdrl")) if header.is_none() => header = Some(chunk),
                (b"LIST", Some(b"movi")) if movi.is_none() => movi = Some(chunk),
                (b"idx1", _) if idx1.is_none() => idx1 = Some(chunk),
                _ => {}
            }
        }
        let kinds = match header {
            Some(header) => self.vlc_kinds(&header)?,
            None => Vec::new(),
        };
        let open_dml = match header {
            Some(header) => self.open_dml(&header, stream)?,
            None => None,
        };
        let every_idx1_entry = match (idx1, movi) {
            (Some(idx1), Some(movi)) => self.idx1(&idx1, &movi)?,
            _ => None,
        };
        let idx1 = every_idx1_entry.as_ref().map(|entries| {
            entries
                .iter()
                .filter(|listed| is_of_the_video(listed.name, stream))
                .map(|listed| listed.entry)
                .collect()
        });
        let vlc_loads_idx1 = !self.has_a_riff_avix(&riff)?;
        let mut indexes = Indexes::as_listed(idx1, open_dml, first_riff_end, vlc_loads_idx1);
        let loaded_idx1 = every_idx1_entry.as_deref().filter(|_| vlc_loads_idx1);
        indexes.found_in_the_file =
            self.found_in_the_file(&indexes.vlc, &kinds, header, loaded_idx1, movi, stream)?;
        // From input it cannot seek in, such as a pipe, FFmpeg loads no index and reads the
        // chunks in the order they are stored (`avi_read_header` and `avi_sync` in `avidec.c`),
        // as VLC does (`Demux_UnSeekable` in `avi.c`).
        if let (false, Some(movi), Some(header)) = (indexes.vlc.is_empty(), movi, header) {
            let streams = self.ffmpeg_streams(&header)?;
            indexes.in_stored_order = match self.stored_in_order(&movi, stream, streams)? {
                None => Some(Disagreement::UnknownChunk),
                Some(stored) if stored != indexes.vlc => Some(Disagreement::StoredOrder),
                Some(_) => None,
            };
        }
        // From a pipe, FFmpeg searches a chunk longer than the size the header `RIFF` gives for
        // other chunks, and without this check seizurecheck would pass a file whose player shows
        // them. Why:
        // `docs/adr/0223-an-avi-file-gets-a-verdict-only-where-ffmpeg-reads-its-chunks-alike-from-a-pipe.md`.
        if let Some((header, movi)) = self.ffmpeg_header_and_movi(&riff)? {
            let streams = self.ffmpeg_streams(&header)?;
            indexes.read_otherwise_from_a_pipe =
                self.read_otherwise_from_a_pipe(&riff, &movi, streams)?;
        }
        Ok(indexes)
    }

    /// The first list `hdrl` and the first list `movi` as FFmpeg finds them: it reads the chunks
    /// from the start of the file on, into every list but `INFO` and `ncdt`, which it reads whole,
    /// and stops at the first list `movi`, at any depth (`avi_read_header` in `avidec.c`). FFmpeg
    /// also ends the header at a chunk over 1,000,000 bytes it does not know and logs an error
    /// there, and seizurecheck refuses a file whose opening logs an error (`check_the_opening`).
    fn ffmpeg_header_and_movi(&mut self, riff: &Chunk) -> io::Result<Option<(Chunk, Chunk)>> {
        let mut header = None;
        let mut next = riff.data_start() + LIST_TYPE_LENGTH;
        while let Some(chunk) = self.chunk(next)? {
            next = match self.list_type(&chunk)?.as_ref() {
                Some(b"movi") => return Ok(header.map(|header| (header, chunk))),
                Some(b"INFO" | b"ncdt") => chunk.end(),
                Some(kind) => {
                    if kind == b"hdrl" && header.is_none() {
                        header = Some(chunk);
                    }
                    chunk.data_start() + LIST_TYPE_LENGTH
                }
                None => chunk.next(),
            };
        }
        Ok(None)
    }

    /// Whether FFmpeg, with `streams` streams, reading the chunks in the order they are stored
    /// from the list `movi` on, takes a chunk from the file that it searches byte by byte for
    /// other chunks from a pipe (`avi_sync` in `avidec.c`). Where FFmpeg cannot learn the length
    /// of its input, it takes a chunk no longer than the size the header `riff` gives plus the
    /// header's own 8 bytes, and any chunk where that size is 0 (`avi_read_header`). From the
    /// file it takes a chunk where the last byte of its header plus its length is within the
    /// file. seizurecheck walks the chunks as `stored_in_order` does. From a pipe, FFmpeg holds a
    /// list `movi` or `rec ` against the size like any chunk and searches a longer one, by rules
    /// that can leave out chunks in it, so seizurecheck holds such a list against the size too.
    /// FFmpeg searches a chunk `RIFF` byte by byte from the file and from a pipe, so seizurecheck
    /// walks into one whatever its length where FFmpeg acts on no window of bytes in its header
    /// (`ffmpeg_acts_inside_the_header_of`). Where both readings search byte by byte, seizurecheck
    /// cannot follow FFmpeg's search, so the file counts as read otherwise where a chunk longer
    /// than the size still fits in the file after that point. A chunk no longer than the size
    /// that the file ends inside, which FFmpeg takes from a pipe and searches from the file, is
    /// left to the reading of a cut file.
    fn read_otherwise_from_a_pipe(
        &mut self,
        riff: &Chunk,
        movi: &Chunk,
        streams: usize,
    ) -> io::Result<bool> {
        if riff.length == 0 {
            return Ok(false);
        }
        let longest_from_a_pipe = u64::from(riff.length) + CHUNK_HEADER_LENGTH;
        let mut next = movi.data_start() + LIST_TYPE_LENGTH;
        while let Some(chunk) = self.chunk(next)? {
            // FFmpeg's search starts at the byte after the start of the chunk, and takes a chunk
            // from the file where the last byte of its header plus its length is within the file.
            let a_longer_chunk_fits_after_it =
                chunk.start + 1 + CHUNK_HEADER_LENGTH + longest_from_a_pipe <= self.length;
            let longer = u64::from(chunk.length) > longest_from_a_pipe;
            next = match self.step_in_order(&chunk, streams)? {
                Step::Search => return Ok(a_longer_chunk_fits_after_it),
                // FFmpeg searches a chunk `RIFF` byte by byte from the file and from a pipe, and
                // finds the list in it where it acts on no window of bytes before the list.
                Step::Into(start) if &chunk.name == b"RIFF" => {
                    if self.ffmpeg_acts_inside_the_header_of(
                        &chunk,
                        longest_from_a_pipe,
                        streams,
                    )? {
                        return Ok(a_longer_chunk_fits_after_it);
                    }
                    start
                }
                _ if longer => {
                    let taken_from_the_file =
                        chunk.data_start() - 1 + u64::from(chunk.length) <= self.length;
                    return Ok(taken_from_the_file || a_longer_chunk_fits_after_it);
                }
                Step::Into(start) => start,
                Step::Over(_) if chunk.end() > self.length => return Ok(false),
                Step::Over(_) => chunk.next(),
            };
        }
        Ok(false)
    }

    /// Whether FFmpeg, from the file or from a pipe, acts on a window of 8 bytes that starts
    /// inside the header of the chunk `riff`, before the list in it, where it looks for the next
    /// chunk byte by byte (`avi_sync`): one whose first byte is below 128, whose length passes
    /// the test of that reading, and whose name FFmpeg acts on (`ffmpeg_acts_on`). From a pipe
    /// the test is that the length is at most `longest_from_a_pipe`, and from the file that the
    /// window's last byte plus its length is within the file, or within that length where the
    /// file is shorter. Where it does, seizurecheck cannot follow the reading.
    fn ffmpeg_acts_inside_the_header_of(
        &mut self,
        riff: &Chunk,
        longest_from_a_pipe: u64,
        streams: usize,
    ) -> io::Result<bool> {
        let header = CHUNK_HEADER_LENGTH + LIST_TYPE_LENGTH;
        // The last window starts at the last byte of the header.
        let Some(bytes) = self.bytes(riff.start, header + CHUNK_HEADER_LENGTH - 1)? else {
            return Ok(false);
        };
        let longest_from_the_file = self.length.max(longest_from_a_pipe);
        Ok((1..header).any(|offset| {
            let at = usize::try_from(offset).expect("a window within the header");
            let name = array_at::<4>(&bytes, at);
            let length = u64::from(u32::from_le_bytes(array_at::<4>(&bytes, at + 4)));
            let last_byte = riff.start + offset + CHUNK_HEADER_LENGTH - 1;
            let passes =
                length <= longest_from_a_pipe || last_byte + length <= longest_from_the_file;
            name[0] < 128 && passes && ffmpeg_acts_on(name, streams)
        }))
    }

    /// What FFmpeg and VLC, reading the chunks in the order they are stored, do at `chunk` in a
    /// file where FFmpeg sets up `streams` streams (`avi_sync` and `in_order`).
    fn step_in_order(&mut self, chunk: &Chunk, streams: usize) -> io::Result<Step> {
        let list_type = self
            .bytes(chunk.data_start(), LIST_TYPE_LENGTH)?
            .map(|kind| array_at::<4>(&kind, 0));
        match (&chunk.name, list_type.as_ref()) {
            (b"LIST", Some(b"movi" | b"rec ")) | (b"RIFF", Some(b"AVIX")) => {
                return Ok(Step::Into(chunk.data_start() + LIST_TYPE_LENGTH));
            }
            (b"LIST" | b"RIFF", _) => return Ok(Step::Search),
            _ => {}
        }
        Ok(match in_order(chunk.name, streams) {
            InOrder::Searched => Step::Search,
            InOrder::PaletteChange if !self.is_a_whole_palette_change(chunk)? => Step::Search,
            taken => Step::Over(taken),
        })
    }

    /// What [`contradiction`] gives.
    fn contradiction(&mut self) -> io::Result<Option<String>> {
        let Some(riff) = self.chunk(0)?.filter(|chunk| &chunk.name == b"RIFF") else {
            return Ok(None);
        };
        let Some((header, movi)) = self.ffmpeg_header_and_movi(&riff)? else {
            return Ok(None);
        };
        let streams = self.ffmpeg_streams(&header)?;
        // FFmpeg reads a list `movi` of length 0, as a writer to a pipe leaves it, to the end of
        // the file (`avi_read_header`). A writer to a pipe can also leave 0xFFFFFFFF.
        let stated = !matches!(movi.length, 0 | u32::MAX);
        let end = if stated {
            movi.end().min(self.length)
        } else {
            self.length
        };
        let mut next = movi.data_start() + LIST_TYPE_LENGTH;
        // The lists inside `movi` the walk is in, the innermost last.
        let mut lists: Vec<Chunk> = Vec::new();
        while next < end {
            let Some(chunk) = self.chunk(next)? else {
                return Ok(Some(format!(
                    "the file ends inside the header of the AVI chunk at byte {next}, after {} \
                     of its {CHUNK_HEADER_LENGTH} bytes",
                    self.length - next
                )));
            };
            if chunk.end() > self.length {
                return Ok(Some(ends_inside("AVI chunk", &chunk, self.length)));
            }
            if stated && chunk.end() > movi.end() {
                return Ok(Some(past_the_end(&chunk, &movi)));
            }
            // Each list lies inside the one around it, as checked when the walk went into it, so
            // only the innermost list that has not ended bounds the chunk.
            while lists.last().is_some_and(|list| chunk.start >= list.end()) {
                lists.pop();
            }
            if let Some(list) = lists.last()
                && chunk.end() > list.end()
            {
                return Ok(Some(past_the_end(&chunk, list)));
            }
            if matches!(&chunk.name, b"LIST" | b"RIFF") {
                if u64::from(chunk.length) < LIST_TYPE_LENGTH {
                    return Ok(Some(format!(
                        "the AVI list at byte {} states {} bytes, fewer than the \
                         {LIST_TYPE_LENGTH} of its type",
                        chunk.start, chunk.length
                    )));
                }
                if lists.len() == DEEPEST_LISTS {
                    return Ok(Some(format!(
                        "the AVI list at byte {} lies inside {DEEPEST_LISTS} lists inside the list \
                         movi, and seizurecheck follows lists only {DEEPEST_LISTS} deep",
                        chunk.start
                    )));
                }
            }
            next = match self.step_in_order(&chunk, streams)? {
                Step::Into(start) => {
                    lists.push(chunk);
                    start
                }
                Step::Search if in_order(chunk.name, streams) == InOrder::Searched => {
                    if matches!(&chunk.name, b"LIST" | b"RIFF") {
                        return Ok(None);
                    }
                    return Ok(Some(not_read_as_a_chunk(&chunk, streams)));
                }
                // A change of palette FFmpeg does not read whole.
                Step::Search => return Ok(None),
                Step::Over(_) => {
                    if &chunk.name == b"JUNK"
                        && let Some((stream, held)) = self.chunk_of_a_stream_in(&chunk, streams)?
                    {
                        return Ok(Some(format!(
                            "the JUNK chunk at byte {} holds a chunk of stream {stream} at byte \
                             {held}",
                            chunk.start
                        )));
                    }
                    chunk.next()
                }
            };
        }
        // The file ends where a chunk ends, inside the list. The byte of padding after the last
        // chunk is not counted, so that a file without it is not called cut for that alone.
        if stated && movi.end() > next.max(self.length) {
            return Ok(Some(ends_inside("AVI list movi", &movi, self.length)));
        }
        Ok(None)
    }

    /// What [`ends_inside_the_chunk_of`] gives for the chunk whose data starts at `data`.
    fn ends_inside_the_chunk_of(&mut self, data: u64) -> io::Result<Option<String>> {
        let Some(start) = data.checked_sub(CHUNK_HEADER_LENGTH) else {
            return Ok(None);
        };
        Ok(self
            .chunk(start)?
            .filter(|chunk| chunk.end() > self.length)
            .map(|chunk| ends_inside("AVI chunk", &chunk, self.length)))
    }

    /// The number of the stream and the byte of the first whole chunk of a stream that starts
    /// inside the data of `junk`, in a file where FFmpeg sets up `streams` streams: at an even
    /// offset, as a writer would put it, with data, and with letters VLC knows, so that bytes of
    /// padding are not taken for one. `None` where none does, and for a chunk longer than VLC
    /// reads, which seizurecheck does not search.
    fn chunk_of_a_stream_in(
        &mut self,
        junk: &Chunk,
        streams: usize,
    ) -> io::Result<Option<(usize, u64)>> {
        if CHUNK_HEADER_LENGTH + u64::from(junk.length) > LONGEST_CHUNK_VLC_READS {
            return Ok(None);
        }
        let Some(data) = self.bytes(junk.data_start(), u64::from(junk.length))? else {
            return Ok(None);
        };
        Ok((0..data.len())
            .step_by(2)
            .find_map(|at| Some((held_stream(&data[at..], streams)?, at)))
            .map(|(stream, at)| (stream, junk.data_start() + at as u64)))
    }

    /// What the stream headers and the stored chunks show where VLC takes other chunks of the
    /// stream with the number `stream` than FFmpeg (`Indexes::found_in_the_file`).
    /// `vlc` is the index VLC goes by, `kinds` what VLC takes each stream for, and `idx1` the
    /// entries of `idx1` where VLC loads it.
    fn found_in_the_file(
        &mut self,
        vlc: &[Entry],
        kinds: &[Option<Kind>],
        header: Option<Chunk>,
        idx1: Option<&[NamedEntry]>,
        movi: Option<Chunk>,
        stream: usize,
    ) -> io::Result<Option<Disagreement>> {
        if !numbers_as_ffmpeg(kinds, stream) {
            return Ok(Some(Disagreement::StreamNumbers));
        }
        for entry in vlc {
            let stored = self.chunk(entry.start)?.map(|chunk| chunk.length);
            if stored != Some(entry.length) {
                return Ok(Some(Disagreement::Lengths));
            }
        }
        // VLC sets up a track for each stream it keeps, numbered in their order, and reads on
        // from the last chunk any index it loads lists for any of its tracks (`avi_index_Append`
        // and `AVI_IndexLoad` in `avi.c`).
        let tracks: Vec<Kind> = kinds.iter().flatten().copied().collect();
        let mut listed = Vec::new();
        if let Some(header) = header {
            // VLC takes the OpenDML index of its n-th track from the n-th list `strl`, though it
            // numbers only the streams it keeps (`AVI_IndexLoad_indx`).
            for track in 0..tracks.len() {
                if let Some(entries) = self.open_dml(&header, track)? {
                    listed.extend(entries.iter().map(|entry| entry.start));
                }
            }
        }
        if let Some(entries) = idx1 {
            listed.extend(
                entries
                    .iter()
                    .filter(|listed| is_loaded_by_vlc(listed.name, &tracks))
                    .map(|listed| listed.entry.start),
            );
        }
        // Without an index, every reader reads the chunks in the order they are stored.
        let (Some(&last_listed), Some(movi)) = (listed.iter().max(), movi) else {
            return Ok(None);
        };
        if vlc.is_empty() {
            return Ok(Some(Disagreement::NoneListed));
        }
        // FFmpeg stops where the index ends when it reads the chunks by the index, and VLC reads
        // on and shows every chunk of the stream it finds.
        Ok(self
            .reads_on_past(last_listed, &movi, stream)?
            .then_some(Disagreement::StoredAfterTheIndex))
    }

    /// The chunks of the stream with the number `stream` in the order they are stored from the
    /// list `movi` on, as FFmpeg, with `streams` streams, and VLC take them where they read the
    /// chunks in that order (`in_order`). `None` where a chunk is not one that both pass over by
    /// its length or read into: there FFmpeg looks for chunks byte by byte.
    fn stored_in_order(
        &mut self,
        movi: &Chunk,
        stream: usize,
        streams: usize,
    ) -> io::Result<Option<Vec<Entry>>> {
        let mut found = Vec::new();
        let mut next = movi.data_start() + LIST_TYPE_LENGTH;
        while let Some(chunk) = self.chunk(next)? {
            let taken = match self.step_in_order(&chunk, streams)? {
                Step::Into(start) => {
                    next = start;
                    continue;
                }
                Step::Search => return Ok(None),
                Step::Over(taken) => taken,
            };
            if let InOrder::Packet(number) = taken
                && number == stream
            {
                found.push(Entry {
                    start: chunk.start,
                    length: chunk.length,
                });
            }
            // The file ends inside the chunk. FFmpeg takes a packet the file ends inside as one,
            // and looks for a chunk byte by byte inside any other chunk.
            if chunk.end() > self.length {
                return Ok(matches!(taken, InOrder::Packet(_)).then_some(found));
            }
            next = chunk.next();
        }
        Ok(Some(found))
    }

    /// Whether FFmpeg reads the whole of a chunk named as a change of palette as one: it reads
    /// the first entry it changes, how many, two bytes of flags and that many entries, 256 where
    /// the first is 0 and the count 0, and looks for the next chunk byte by byte after them
    /// (`avi_sync`). It reads a chunk longer than the part before the entries and 256 entries
    /// as a packet instead, longer than any whole change of palette.
    fn is_a_whole_palette_change(&mut self, chunk: &Chunk) -> io::Result<bool> {
        let Some(header) = self.bytes(chunk.data_start(), 2)? else {
            return Ok(false);
        };
        let [first, count] = [header[0], header[1]];
        let last = first.wrapping_add(count).wrapping_sub(1);
        let entries = if last >= first {
            u32::from(last - first) + 1
        } else {
            0
        };
        Ok(chunk.length == PALETTE_CHANGE_HEADER_LENGTH + PALETTE_ENTRY_LENGTH * entries)
    }

    /// Whether VLC, once the index of the stream with the number `stream` has run out, finds a
    /// chunk of it as it reads on from the chunk at `last_listed`, or from the first chunk in the
    /// list `movi` where that chunk starts before it (`Demux_Seekable` in `avi.c`).
    fn reads_on_past(&mut self, last_listed: u64, movi: &Chunk, stream: usize) -> io::Result<bool> {
        let first_in_movi = movi.data_start() + LIST_TYPE_LENGTH;
        if last_listed < first_in_movi {
            return self.reads_on_into(first_in_movi, stream);
        }
        match self
            .vlc_packet(last_listed)?
            .and_then(|packet| packet.next())
        {
            Some(next) => self.reads_on_into(next, stream),
            None => Ok(false),
        }
    }

    /// What VLC takes each stream of the file for, in the order of their lists `strl`. `None`
    /// for a stream VLC leaves out: one without a header it reads or a format, one whose scale
    /// is 0 or greater than its rate, and one of a type other than video and audio, such as
    /// subtitles of the type `txts` (`Open` in `avi.c`).
    fn vlc_kinds(&mut self, header: &Chunk) -> io::Result<Vec<Option<Kind>>> {
        let mut kinds = Vec::new();
        for list in self.children(header)? {
            if self.list_type(&list)? != Some(*b"strl") {
                continue;
            }
            let children = self.children(&list)?;
            let header = match children.iter().find(|chunk| &chunk.name == b"strh") {
                Some(chunk) => self.contents(chunk)?,
                None => None,
            };
            let format = match children.iter().find(|chunk| &chunk.name == b"strf") {
                Some(chunk) => Some(self.contents(chunk)?.unwrap_or_default()),
                None => None,
            };
            kinds.push(vlc_kind(header.as_deref(), format.as_deref()));
        }
        Ok(kinds)
    }

    /// How many streams FFmpeg sets up: one for each stream header `strh` but of the type `pads`,
    /// and one alone in a file whose first stream is of the type `iavs` or `ivas`, DV with its
    /// audio (`avi_read_header` in `avidec.c`).
    fn ffmpeg_streams(&mut self, header: &Chunk) -> io::Result<usize> {
        let mut types = Vec::new();
        for list in self.children(header)? {
            if self.list_type(&list)? != Some(*b"strl") {
                continue;
            }
            for chunk in self.children(&list)? {
                if &chunk.name == b"strh" {
                    types.push(self.bytes(chunk.data_start(), 4)?);
                }
            }
        }
        types.retain(|kind| kind.as_deref() != Some(b"pads"));
        Ok(match types.first() {
            Some(Some(kind)) if matches!(kind.as_slice(), b"iavs" | b"ivas") => 1,
            _ => types.len(),
        })
    }

    /// Whether the file has a `RIFF` chunk `AVIX` after its first `RIFF` chunk, which makes VLC
    /// take it for an OpenDML file and leave `idx1` unread.
    fn has_a_riff_avix(&mut self, first: &Chunk) -> io::Result<bool> {
        for chunk in self.chunks(first.next(), self.length)? {
            if &chunk.name == b"RIFF"
                && self.bytes(chunk.data_start(), LIST_TYPE_LENGTH)?.as_deref() == Some(b"AVIX")
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether VLC, reading on from `start`, finds a chunk it takes for one of the stream with
    /// the number `stream` (`Demux_Seekable`, `AVI_PacketGetHeader` and `AVI_PacketNext` in
    /// `avi.c`).
    fn reads_on_into(&mut self, start: u64, stream: usize) -> io::Result<bool> {
        let mut next = start;
        while let Some(packet) = self.vlc_packet(next)? {
            if is_read_on_as_the_stream(packet.chunk.name, stream) {
                return Ok(true);
            }
            let Some(after) = packet.next() else {
                break;
            };
            next = after;
        }
        Ok(false)
    }

    /// The chunk at `start` as VLC reads on through the file. `None` where fewer than
    /// `VLC_PACKET_PEEK_LENGTH` bytes are left, where VLC stops.
    fn vlc_packet(&mut self, start: u64) -> io::Result<Option<Packet>> {
        Ok(self
            .bytes(start, VLC_PACKET_PEEK_LENGTH)?
            .map(|peek| Packet {
                chunk: Chunk::from_header(start, &peek),
                kind: array_at::<4>(&peek, 8),
            }))
    }

    /// The entries of the OpenDML index of the stream with the number `stream`, from the part
    /// `indx` in the header of the stream, the list `strl` with that number.
    fn open_dml(&mut self, header: &Chunk, stream: usize) -> io::Result<Option<Vec<Entry>>> {
        let mut streams = Vec::new();
        for chunk in self.children(header)? {
            if self.list_type(&chunk)? == Some(*b"strl") {
                streams.push(chunk);
            }
        }
        let Some(stream_header) = streams.get(stream) else {
            return Ok(None);
        };
        let Some(indx) = self
            .children(stream_header)?
            .into_iter()
            .find(|chunk| &chunk.name == b"indx")
        else {
            return Ok(None);
        };
        let Some(data) = self.contents(&indx)? else {
            return Ok(None);
        };
        let Some(part) = Part::of(&data) else {
            return Ok(None);
        };
        if part.kind != INDEX_OF_INDEXES {
            return Ok(Some(part.listed(&data)));
        }
        let mut listed = Vec::new();
        for start in part.parts(&data) {
            // VLC stops at the first part it cannot read, and passes over a chunk that is not
            // part of an index.
            let Some(chunk) = self.chunk(start)? else {
                break;
            };
            if !is_part_of_an_index(chunk.name) {
                continue;
            }
            let Some(data) = self.contents(&chunk)? else {
                break;
            };
            let Some(part) = Part::of(&data) else {
                break;
            };
            if part.kind == INDEX_OF_CHUNKS {
                listed.extend(part.listed(&data));
            }
        }
        Ok(Some(listed))
    }

    /// The entries of `idx1` with the names of their chunks, with the offsets counted from where
    /// VLC counts them.
    fn idx1(&mut self, idx1: &Chunk, movi: &Chunk) -> io::Result<Option<Vec<NamedEntry>>> {
        let Some(data) = self.contents(idx1)? else {
            return Ok(None);
        };
        let whole =
            usize::try_from(idx1.length).map_or(data.len(), |length| length.min(data.len()));
        let entries: Vec<Idx1Entry> = data[..whole]
            .as_chunks::<IDX1_ENTRY_LENGTH>()
            .0
            .iter()
            .map(|entry| Idx1Entry {
                name: array_at::<4>(entry, 0),
                offset: u32::from_le_bytes(array_at::<4>(entry, 8)),
                length: u32::from_le_bytes(array_at::<4>(entry, 12)),
            })
            .collect();
        let base = self.idx1_base(&entries, movi)?;
        Ok(Some(
            entries
                .iter()
                .map(|entry| {
                    let start = base.wrapping_add(u64::from(entry.offset));
                    NamedEntry {
                        name: entry.name,
                        entry: Entry {
                            start,
                            length: entry.length,
                        },
                    }
                })
                .collect(),
        ))
    }

    /// Where VLC counts the offsets of `idx1` from (`AVI_IndexFind_idx1` in
    /// `modules/demux/avi/avi.c`): from the tag `movi` when the first chunk listed would start
    /// before it, from the start of the file when the first chunk listed is not one of a stream
    /// counted from `movi`, or the last one ends after the list `movi`, and from `movi` else.
    fn idx1_base(&mut self, entries: &[Idx1Entry], movi: &Chunk) -> io::Result<u64> {
        let movi_tag = movi.data_start();
        let first = entries
            .iter()
            .take(IDX1_ENTRIES_VLC_LOOKS_AT)
            .filter(|entry| entry.length > 0)
            .map(|entry| u64::from(entry.offset))
            .min();
        let Some(first) = first else {
            return Ok(0);
        };
        if first < movi_tag {
            return Ok(movi_tag);
        }
        let named = self.bytes(movi_tag + first, 4)?;
        let mut base = match named {
            Some(name) if !names_a_chunk_of_a_stream(&name) => 0,
            _ => movi_tag,
        };
        if let Some(last) = entries.last() {
            let data_end = base + u64::from(last.offset) + u64::from(last.length);
            // VLC compares with the start of the list and the length of its data, which is where
            // its data ends less the 8 bytes of its header.
            if data_end > movi.start + u64::from(movi.length) {
                base = 0;
            }
        }
        Ok(base)
    }

    /// The chunks inside a `LIST` chunk, after its type.
    fn children(&mut self, list: &Chunk) -> io::Result<Vec<Chunk>> {
        self.chunks(
            list.data_start() + LIST_TYPE_LENGTH,
            list.end().min(self.length),
        )
    }

    /// The chunks one after the other from `start` up to `end`.
    fn chunks(&mut self, start: u64, end: u64) -> io::Result<Vec<Chunk>> {
        let mut chunks = Vec::new();
        let mut next = start;
        while next + CHUNK_HEADER_LENGTH <= end {
            let Some(chunk) = self.chunk(next)? else {
                break;
            };
            next = chunk.next();
            chunks.push(chunk);
        }
        Ok(chunks)
    }

    /// The chunk that starts at `start`. `None` when the file ends inside its header.
    fn chunk(&mut self, start: u64) -> io::Result<Option<Chunk>> {
        Ok(self
            .bytes(start, CHUNK_HEADER_LENGTH)?
            .map(|header| Chunk::from_header(start, &header)))
    }

    /// The type of a `LIST` chunk. `None` for another chunk, and for a list the file ends in.
    fn list_type(&mut self, chunk: &Chunk) -> io::Result<Option<[u8; 4]>> {
        if &chunk.name != b"LIST" {
            return Ok(None);
        }
        Ok(self
            .bytes(chunk.data_start(), LIST_TYPE_LENGTH)?
            .map(|kind| array_at::<4>(&kind, 0)))
    }

    /// The data of a chunk and its padding, as VLC reads it. `None` for a chunk VLC does not
    /// read: one the file ends inside, or one longer than it reads.
    fn contents(&mut self, chunk: &Chunk) -> io::Result<Option<Vec<u8>>> {
        let even = u64::from(chunk.length) + u64::from(chunk.length & 1);
        if CHUNK_HEADER_LENGTH + even > LONGEST_CHUNK_VLC_READS {
            return Ok(None);
        }
        self.bytes(chunk.data_start(), even)
    }

    /// `count` bytes from `start`. `None` when the file ends before.
    fn bytes(&mut self, start: u64, count: u64) -> io::Result<Option<Vec<u8>>> {
        let end = start.checked_add(count).filter(|&end| end <= self.length);
        let (Some(end), Ok(count)) = (end, usize::try_from(count)) else {
            return Ok(None);
        };
        // A move within the buffer keeps it, so reading the headers of the chunks an index lists,
        // one after the other, reads the file once.
        match i64::try_from(start)
            .ok()
            .zip(i64::try_from(self.position).ok())
        {
            Some((to, from)) => self.file.seek_relative(to - from)?,
            None => {
                self.file.seek(SeekFrom::Start(start))?;
            }
        }
        let mut bytes = vec![0; count];
        self.file.read_exact(&mut bytes)?;
        self.position = end;
        Ok(Some(bytes))
    }
}

/// The header of a part of the OpenDML index, as VLC reads it (`AVI_ChunkRead_indx` in
/// `modules/demux/avi/libavi.c`).
struct Part {
    sub_kind: u8,
    kind: u8,
    entries_in_use: u32,
}

impl Part {
    /// The header at the start of a part's data. `None` for data too short to hold it.
    fn of(data: &[u8]) -> Option<Self> {
        (data.len() >= OPEN_DML_ENTRIES_START).then(|| Self {
            sub_kind: data[2],
            kind: data[3],
            entries_in_use: u32::from_le_bytes(array_at::<4>(data, 4)),
        })
    }

    /// The entries in use that fit in the data, each `length` bytes long.
    fn entries<'data>(
        &self,
        data: &'data [u8],
        length: usize,
    ) -> impl Iterator<Item = &'data [u8]> {
        let in_use = usize::try_from(self.entries_in_use).unwrap_or(usize::MAX);
        data[OPEN_DML_ENTRIES_START..]
            .chunks_exact(length)
            .take(in_use)
    }

    /// The chunks a part that lists chunks lists. A part of another kind lists none for VLC.
    fn listed(&self, data: &[u8]) -> Vec<Entry> {
        let base = u64::from_le_bytes(array_at::<8>(data, 12));
        // VLC reads the length of an entry of an index of fields whole, with the bit that marks
        // a frame that is not a key frame.
        let (entry_length, length_mask) = match (self.kind, self.sub_kind) {
            (INDEX_OF_CHUNKS, INDEX_OF_FRAMES) => (CHUNK_ENTRY_LENGTH, !NOT_A_KEY_FRAME),
            (INDEX_OF_CHUNKS, INDEX_OF_FIELDS) => (FIELDS_ENTRY_LENGTH, u32::MAX),
            _ => return Vec::new(),
        };
        self.entries(data, entry_length)
            .map(|entry| Entry {
                // The offset points at the chunk's data, after its name and length.
                start: base
                    .wrapping_add(u64::from(u32::from_le_bytes(array_at::<4>(entry, 0))))
                    .wrapping_sub(CHUNK_HEADER_LENGTH),
                length: u32::from_le_bytes(array_at::<4>(entry, 4)) & length_mask,
            })
            .collect()
    }

    /// Where the parts start that a part that points at parts points at.
    fn parts(&self, data: &[u8]) -> Vec<u64> {
        self.entries(data, PART_ENTRY_LENGTH)
            .map(|entry| u64::from_le_bytes(array_at::<8>(entry, 0)))
            .collect()
    }
}

/// Whether VLC reads a chunk with this name as a part of the OpenDML index: `indx`, or a name
/// that starts or ends with `ix`, such as `ix00` (`AVI_ChunkRead` in `libavi.c`).
fn is_part_of_an_index(name: [u8; 4]) -> bool {
    &name == b"indx" || name.starts_with(b"ix") || name.ends_with(b"ix")
}

/// What a reader that reads the chunks in the order they are stored does at a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// It reads into the list or `RIFF` chunk, from the chunk that starts here on.
    Into(u64),
    /// It passes over the chunk by its length, or takes it as `InOrder` says.
    Over(InOrder),
    /// It looks for the next chunk byte by byte.
    Search,
}

/// What FFmpeg, reading the chunks in the order they are stored, does with a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InOrder {
    /// Passes over it by its length.
    PassedOver,
    /// Reads it as a packet of the stream with this number.
    Packet(usize),
    /// Reads it as a change of palette.
    PaletteChange,
    /// Looks for the next chunk byte by byte inside it.
    Searched,
}

/// What FFmpeg, with `streams` streams, does with a chunk with this name as it reads the chunks in
/// the order they are stored (`avi_sync` in `avidec.c`). It passes over `JUNK`, `idx1`, `indx`
/// and parts of an index such as `ix00` and `00ix` of one of its streams, and searches a chunk
/// `##wc`. It takes a chunk with the number of one of its streams for a packet, or a change of
/// palette, but searches one whose letters are not ASCII, as it does any other chunk.
fn in_order(name: [u8; 4], streams: usize) -> InOrder {
    let [first, second, third, fourth] = name;
    let of_a_stream =
        |tens: u8, units: u8| stream_number([tens, units, 0, 0]).filter(|&number| number < streams);
    if matches!(&name, b"JUNK" | b"idx1" | b"indx")
        || (&[first, second] == b"ix" && of_a_stream(third, fourth).is_some())
    {
        return InOrder::PassedOver;
    }
    let Some(number) = of_a_stream(first, second) else {
        return InOrder::Searched;
    };
    match &[third, fourth] {
        b"ix" => InOrder::PassedOver,
        b"pc" => InOrder::PaletteChange,
        b"wc" => InOrder::Searched,
        _ if !third.is_ascii() || !fourth.is_ascii() => InOrder::Searched,
        _ => InOrder::Packet(number),
    }
}

/// The stream of a whole chunk with data at the start of `bytes`, with letters VLC knows, a
/// packet or a change of palette, in a file where FFmpeg sets up `streams` streams.
fn held_stream(bytes: &[u8], streams: usize) -> Option<usize> {
    let header = usize::try_from(CHUNK_HEADER_LENGTH).expect("8 fits");
    let held = Chunk::from_header(0, bytes.get(..header)?);
    let length = usize::try_from(held.length).ok()?;
    let stream = match in_order(held.name, streams) {
        InOrder::Packet(stream) => stream,
        // A change of palette changes the colours of the pictures after it.
        InOrder::PaletteChange => stream_number(held.name)?,
        InOrder::PassedOver | InOrder::Searched => return None,
    };
    (matches!(named(held.name), Named::Of(_) | Named::Palette)
        && length != 0
        && length <= bytes.len() - header)
        .then_some(stream)
}

/// What VLC takes a chunk with this name for, from the two letters after its number.
fn named(name: [u8; 4]) -> Named {
    let [.., first, second] = name;
    match &[first, second] {
        b"wb" => Named::Of(Kind::Audio),
        b"dc" | b"db" | b"AC" => Named::Of(Kind::Video),
        b"tx" | b"sb" => Named::Of(Kind::Subtitles),
        b"pc" => Named::Palette,
        _ => Named::Unknown,
    }
}

/// Whether VLC takes an entry with this name for one of the video stream with the number
/// `stream`: two digits that give the number, and the letters of video or letters it does not
/// know (`AVI_IndexLoad_idx1` in `avi.c`).
fn is_of_the_video(name: [u8; 4], stream: usize) -> bool {
    stream_number(name) == Some(stream)
        && matches!(named(name), Named::Of(Kind::Video) | Named::Unknown)
}

/// Whether VLC gives the stream with the number `stream` the number FFmpeg gives it, from what VLC
/// takes each stream for, `kinds`: where it keeps every stream before it. A video VLC leaves out
/// itself it does not show, so it keeps its verdict.
fn numbers_as_ffmpeg(kinds: &[Option<Kind>], stream: usize) -> bool {
    kinds
        .get(..stream)
        .is_some_and(|before| before.iter().all(Option::is_some))
}

/// What VLC takes a stream for from its header `strh` and its format `strf`. `None` for a stream
/// VLC leaves out. VLC takes a video stream whose compression is `DXSB` for subtitles.
fn vlc_kind(header: Option<&[u8]>, format: Option<&[u8]>) -> Option<Kind> {
    let header = header.filter(|header| header.len() >= STRH_LENGTH_VLC_READS)?;
    let format = format?;
    let scale = u32::from_le_bytes(array_at::<4>(header, STRH_SCALE_AT));
    let rate = u32::from_le_bytes(array_at::<4>(header, STRH_RATE_AT));
    if scale == 0 || scale > rate {
        return None;
    }
    let compression = format.get(STRF_COMPRESSION_AT..STRF_COMPRESSION_AT + 4);
    match &array_at::<4>(header, 0) {
        b"vids" if compression == Some(b"DXSB") => Some(Kind::Subtitles),
        b"vids" | b"iavs" | b"ivas" => Some(Kind::Video),
        b"auds" => Some(Kind::Audio),
        _ => None,
    }
}

/// Whether VLC loads an entry of `idx1` with this name for one of its tracks `tracks`: the number
/// the name gives is a track's, and the letters name the kind of that track or are letters VLC
/// does not know (`AVI_IndexLoad_idx1` in `avi.c`).
fn is_loaded_by_vlc(name: [u8; 4], tracks: &[Kind]) -> bool {
    let named = named(name);
    stream_number(name)
        .and_then(|number| tracks.get(number))
        .is_some_and(|&kind| named == Named::Unknown || named == Named::Of(kind))
}

/// Whether VLC, reading on past the index, takes a chunk with this name for one of the stream
/// with the number `stream`: two digits that give the number, and the letters of video or of
/// audio, which VLC hands to the stream with that number whatever it holds (`Demux_Seekable`).
fn is_read_on_as_the_stream(name: [u8; 4], stream: usize) -> bool {
    stream_number(name) == Some(stream)
        && matches!(named(name), Named::Of(Kind::Video | Kind::Audio))
}

/// Whether FFmpeg, looking for the next chunk byte by byte in a file where it sets up `streams`
/// streams, acts on a window of bytes with the name `name` that passes its test of the length:
/// it passes over `JUNK`, `idx1`, `indx` and a part `ix##` of an index of one of its streams,
/// reads into a list, and takes a name that starts with the number of one of its streams
/// (`avi_sync`). seizurecheck counts the last as acted on also where FFmpeg's rules on the order of
/// the chunks would have it look on.
fn ffmpeg_acts_on(name: [u8; 4], streams: usize) -> bool {
    let of_a_stream = |name: [u8; 4]| stream_number(name).is_some_and(|number| number < streams);
    matches!(&name, b"JUNK" | b"idx1" | b"indx" | b"LIST")
        || (name.starts_with(b"ix") && of_a_stream([name[2], name[3], 0, 0]))
        || of_a_stream(name)
}

/// The number of the stream a chunk with this name belongs to: the number its first two
/// characters give where they are digits (`AVI_ParseStreamHeader` in `avi.c`).
fn stream_number(name: [u8; 4]) -> Option<usize> {
    let [tens, units, ..] = name;
    (tens.is_ascii_digit() && units.is_ascii_digit())
        .then(|| usize::from(tens - b'0') * 10 + usize::from(units - b'0'))
}

/// Whether four bytes look like the name of a chunk of a stream to VLC: two digits and two
/// letters, as `00dc`.
fn names_a_chunk_of_a_stream(name: &[u8]) -> bool {
    matches!(name, [tens, units, first, second]
        if tens.is_ascii_digit()
            && units.is_ascii_digit()
            && first.is_ascii_alphabetic()
            && second.is_ascii_alphabetic())
}

/// The `N` bytes at `start`. The caller has checked that they are there.
fn array_at<const N: usize>(bytes: &[u8], start: usize) -> [u8; N] {
    let mut array = [0; N];
    array.copy_from_slice(&bytes[start..start + N]);
    array
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// The list `movi` of the tests: its header at byte 100, its tag at 108, and 1,000 bytes of
    /// data, so that its data ends at byte 1,108.
    const MOVI: Chunk = Chunk {
        start: 100,
        name: *b"LIST",
        length: 1_000,
    };

    /// A file of 2,000 zero bytes with `name` written at byte `at`.
    fn file_with(name: [u8; 4], at: usize) -> Reader<Cursor<Vec<u8>>> {
        let mut bytes = vec![0; 2_000];
        bytes[at..at + 4].copy_from_slice(&name);
        Reader {
            file: BufReader::new(Cursor::new(bytes)),
            position: 0,
            length: 2_000,
        }
    }

    fn idx1_entry(offset: u32, length: u32) -> Idx1Entry {
        Idx1Entry {
            name: *b"00dc",
            offset,
            length,
        }
    }

    fn base(file: &mut Reader<Cursor<Vec<u8>>>, entries: &[Idx1Entry]) -> u64 {
        file.idx1_base(entries, &MOVI)
            .expect("reading memory cannot fail")
    }

    #[test]
    fn vlc_counts_offsets_that_would_start_before_movi_from_movi() {
        let mut file = file_with(*b"JUNK", 0);
        assert_eq!(
            base(&mut file, &[idx1_entry(4, 10), idx1_entry(22, 10)]),
            108
        );
    }

    /// `count` entries without data, then one with data whose offset would start before `movi`.
    fn entries_with_data_after(count: usize) -> Vec<Idx1Entry> {
        let mut entries = vec![idx1_entry(4, 0); count];
        entries.push(idx1_entry(4, 10));
        entries
    }

    #[test]
    fn vlc_finds_a_chunk_with_data_among_the_first_100_entries() {
        let mut file = file_with(*b"JUNK", 0);
        assert_eq!(base(&mut file, &entries_with_data_after(99)), 108);
    }

    #[test]
    fn vlc_counts_from_the_start_of_the_file_where_no_chunk_with_data_is_among_the_first_100() {
        let mut file = file_with(*b"JUNK", 0);
        assert_eq!(base(&mut file, &entries_with_data_after(100)), 0);
    }

    #[test]
    fn vlc_counts_offsets_from_movi_where_a_chunk_of_a_stream_starts_there() {
        // The first chunk listed, at 120 from the tag `movi`, starts at byte 228.
        let mut file = file_with(*b"00dc", 228);
        assert_eq!(
            base(&mut file, &[idx1_entry(120, 10), idx1_entry(138, 10)]),
            108
        );
    }

    #[test]
    fn vlc_counts_offsets_from_the_start_of_the_file_where_movi_leads_elsewhere() {
        // Counted from `movi`, the first chunk would start at byte 228, where no chunk of a
        // stream starts.
        let mut file = file_with(*b"00dc", 120);
        assert_eq!(
            base(&mut file, &[idx1_entry(120, 10), idx1_entry(138, 10)]),
            0
        );
        // Counted from `movi`, the last chunk would end at byte 1,208, after the list.
        let mut file = file_with(*b"00dc", 228);
        assert_eq!(
            base(&mut file, &[idx1_entry(120, 10), idx1_entry(1_000, 100)]),
            0
        );
        // No entry lists a chunk with data.
        let mut file = file_with(*b"00dc", 228);
        assert_eq!(base(&mut file, &[idx1_entry(120, 0)]), 0);
    }

    fn entry(start: u64, length: u32) -> Entry {
        Entry { start, length }
    }

    fn indexes(idx1: Option<Vec<Entry>>, open_dml: Option<Vec<Entry>>) -> Indexes {
        Indexes::as_listed(idx1, open_dml, 2_000, true)
    }

    #[test]
    fn the_two_indexes_agree_on_the_chunks_idx1_can_list() {
        // The OpenDML index lists a third chunk after the first RIFF chunk, which idx1 cannot.
        let both = indexes(
            Some(vec![entry(200, 10), entry(218, 0), entry(226, 10)]),
            Some(vec![
                entry(200, 10),
                entry(218, 0),
                entry(226, 10),
                entry(3_000, 10),
            ]),
        );
        assert_eq!(both.check(&[200, 226, 3_000]), Ok(()));
    }

    #[test]
    fn two_indexes_that_list_other_chunks_or_lengths_disagree() {
        for idx1 in [
            vec![entry(200, 10), entry(226, 10)],
            vec![entry(200, 10), entry(218, 0), entry(200, 10)],
            vec![entry(200, 10), entry(218, 8), entry(226, 10)],
        ] {
            let both = indexes(
                Some(idx1),
                Some(vec![entry(200, 10), entry(218, 0), entry(226, 10)]),
            );
            assert_eq!(
                both.check(&[200, 226]),
                Err(Disagreement::TwoIndexes),
                "{both:?}"
            );
        }
    }

    #[test]
    fn ffmpeg_and_vlc_agree_on_the_chunks_with_data() {
        // Neither shows anything of the empty chunk at 218. The chunk at 200 is listed again
        // after another one, so both read it twice.
        let idx1 = indexes(
            Some(vec![
                entry(200, 10),
                entry(218, 0),
                entry(226, 10),
                entry(200, 10),
            ]),
            None,
        );
        assert_eq!(idx1.check(&[200, 226, 200]), Ok(()));
        assert_eq!(
            idx1.check(&[182, 200, 226]),
            Err(Disagreement::FfmpegAndVlc)
        );
    }

    #[test]
    fn a_chunk_listed_again_right_after_itself_is_read_twice_by_vlc_and_once_by_ffmpeg() {
        let idx1 = indexes(Some(vec![entry(200, 10), entry(200, 10)]), None);
        assert_eq!(idx1.check(&[200]), Err(Disagreement::FfmpegAndVlc));
    }

    #[test]
    fn what_is_found_in_the_file_decides_once_the_two_indexes_agree() {
        for found in [
            Disagreement::StreamNumbers,
            Disagreement::Lengths,
            Disagreement::NoneListed,
            Disagreement::StoredAfterTheIndex,
        ] {
            let idx1 = Indexes {
                found_in_the_file: Some(found),
                ..indexes(Some(vec![entry(200, 10)]), None)
            };
            assert_eq!(idx1.check(&[200]), Err(found));
        }
    }

    #[test]
    fn the_order_the_chunks_are_stored_in_decides_last() {
        for found in [Disagreement::StoredOrder, Disagreement::UnknownChunk] {
            let idx1 = Indexes {
                in_stored_order: Some(found),
                ..indexes(Some(vec![entry(200, 10)]), None)
            };
            assert_eq!(idx1.check(&[200]), Err(found));
            assert_eq!(idx1.check(&[]), Err(Disagreement::FfmpegAndVlc));
        }
    }

    /// A chunk with its header and its data, padded to an even length.
    fn stored(name: [u8; 4], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len()).expect("a short test chunk");
        let mut bytes = [name.as_slice(), &length.to_le_bytes(), data].concat();
        if data.len() % 2 == 1 {
            bytes.push(0);
        }
        bytes
    }

    /// Whether VLC, reading on from the start of `bytes`, finds a chunk of the stream 0.
    fn reads_on_into(bytes: Vec<u8>) -> bool {
        let length = u64::try_from(bytes.len()).expect("a short test file");
        Reader {
            file: BufReader::new(Cursor::new(bytes)),
            position: 0,
            length,
        }
        .reads_on_into(0, 0)
        .expect("reading memory cannot fail")
    }

    #[test]
    fn vlc_reads_on_past_audio_and_idx1_into_a_chunk_of_the_video() {
        let file = [
            stored(*b"01wb", &[0; 9]),
            stored(*b"idx1", &[0; 16]),
            stored(*b"00dc", &[0; 8]),
        ]
        .concat();
        assert!(reads_on_into(file));
    }

    #[test]
    fn vlc_reads_on_into_the_list_movi_of_a_riff_chunk_avix() {
        let movi = [b"movi".as_slice(), &stored(*b"00db", &[0; 8])].concat();
        let avix = [b"AVIX".as_slice(), &stored(*b"LIST", &movi)].concat();
        assert!(reads_on_into(stored(*b"RIFF", &avix)));
    }

    #[test]
    fn vlc_finds_no_chunk_of_the_video_after_audio_a_subtitle_and_a_list_it_passes_over() {
        let info = [b"INFO".as_slice(), &stored(*b"00dc", &[0; 8])].concat();
        let file = [
            stored(*b"01wb", &[0; 8]),
            stored(*b"00tx", &[0; 8]),
            stored(*b"LIST", &info),
        ]
        .concat();
        assert!(!reads_on_into(file));
    }

    #[test]
    fn vlc_finds_a_chunk_of_the_video_only_with_16_bytes_left_from_its_start() {
        assert!(reads_on_into(stored(*b"00dc", &[0; 8])));
        assert!(!reads_on_into(stored(*b"00dc", &[0; 7])[..15].to_vec()));
    }

    /// The packet VLC reads at the start of 16 bytes that start with `name` and `length`, and go
    /// on with `kind`.
    fn packet(name: [u8; 4], length: u32, kind: [u8; 4]) -> Packet {
        let bytes = [name.as_slice(), &length.to_le_bytes(), &kind, &[0; 4]].concat();
        Packet {
            chunk: Chunk::from_header(0, &bytes),
            kind: array_at::<4>(&bytes, 8),
        }
    }

    #[test]
    fn vlc_passes_over_a_chunk_only_up_to_the_longest_length_it_passes_over() {
        let longest = LONGEST_CHUNK_VLC_PASSES_OVER;
        // The longest length is even, so no byte of padding follows.
        let past = u64::from(longest) + 8;
        assert_eq!(packet(*b"JUNK", longest, [0; 4]).next(), Some(past));
        assert_eq!(packet(*b"JUNK", longest + 1, [0; 4]).next(), None);
    }

    #[test]
    fn vlc_reads_into_a_list_rec_whatever_length_it_gives() {
        assert_eq!(packet(*b"LIST", u32::MAX, *b"rec ").next(), Some(12));
        let rec = [b"LIST".as_slice(), &u32::MAX.to_le_bytes(), b"rec "].concat();
        assert!(reads_on_into([rec, stored(*b"00dc", &[0; 8])].concat()));
    }

    /// Where the chunks of the stream 0 start in the order they are stored in a file that is a
    /// list `movi` whose chunks are `chunks`, followed by `after`. `None` where a reader that reads
    /// them in order does not pass over a chunk.
    fn stored_in_order(chunks: &[u8], after: &[u8]) -> Option<Vec<u64>> {
        let movi = stored(*b"LIST", &[b"movi".as_slice(), chunks].concat());
        let bytes = [movi.as_slice(), after].concat();
        let length = u64::try_from(bytes.len()).expect("a short test file");
        let mut file = Reader {
            file: BufReader::new(Cursor::new(bytes)),
            position: 0,
            length,
        };
        let movi = file.chunk(0).expect("memory").expect("a list movi");
        file.stored_in_order(&movi, 0, 2)
            .expect("reading memory cannot fail")
            .map(|found| found.iter().map(|entry| entry.start).collect())
    }

    #[test]
    fn the_chunks_of_the_video_in_the_order_they_are_stored_pass_over_others() {
        let rec = [b"rec ".as_slice(), &stored(*b"00db", &[0; 8])].concat();
        let chunks = [
            stored(*b"00dc", &[0; 8]),
            stored(*b"01wb", &[0; 9]),
            stored(*b"JUNK", &stored(*b"00dc", &[0; 8])),
            stored(*b"ix00", &[0; 8]),
            stored(*b"00ix", &[0; 8]),
            stored(*b"LIST", &rec),
            stored(*b"00dc", &[]),
        ]
        .concat();
        let movi = [b"movi".as_slice(), &stored(*b"00dc", &[0; 8])].concat();
        let avix = [b"AVIX".as_slice(), &stored(*b"LIST", &movi)].concat();
        let after = [stored(*b"idx1", &[0; 16]), stored(*b"RIFF", &avix)].concat();
        assert_eq!(
            stored_in_order(&chunks, &after),
            Some(vec![12, 114, 130, 186])
        );
    }

    #[test]
    fn a_chunk_a_reader_in_order_searches_byte_by_byte_leaves_no_order() {
        let info = [b"INFO".as_slice(), &stored(*b"00dc", &[0; 8])].concat();
        assert_eq!(stored_in_order(&stored(*b"ABCD", &[0; 8]), &[]), None);
        assert_eq!(stored_in_order(&stored(*b"LIST", &info), &[]), None);
        assert_eq!(stored_in_order(&stored(*b"01wc", &[0; 56]), &[]), None);
        // FFmpeg has two streams, so it searches chunks numbered 2 and on.
        let hidden = stored(*b"00dc", &[0; 8]);
        for name in [*b"02dc", *b"ix02", *b"02ix", *b"02pc"] {
            assert_eq!(stored_in_order(&stored(name, &hidden), &[]), None);
        }
        assert_eq!(
            stored_in_order(&stored(*b"01ix", &hidden), &[]),
            Some(vec![])
        );
        assert_eq!(
            stored_in_order(&stored(*b"ix01", &hidden), &[]),
            Some(vec![])
        );
        assert_eq!(stored_in_order(&stored(*b"01\xc0c", &hidden), &[]), None);
        // A chunk other than one of a stream that runs past the end of the file.
        let junk = stored(*b"JUNK", &[0; 8]);
        assert_eq!(stored_in_order(&junk[..12], &[]), None);
        assert_eq!(
            stored_in_order(&stored(*b"00dc", &[0; 8])[..12], &[]),
            Some(vec![12])
        );
    }

    /// How many streams FFmpeg sets up for a header `hdrl` with a list `strl` for each of `types`.
    fn ffmpeg_streams(types: &[[u8; 4]]) -> usize {
        let lists: Vec<u8> = types
            .iter()
            .flat_map(|kind| {
                let strh = stored(*b"strh", &[kind.as_slice(), &[0; 52]].concat());
                stored(*b"LIST", &[b"strl".as_slice(), &strh].concat())
            })
            .collect();
        let header = stored(*b"LIST", &[b"hdrl".as_slice(), &lists].concat());
        let length = u64::try_from(header.len()).expect("a short test file");
        let mut file = Reader {
            file: BufReader::new(Cursor::new(header)),
            position: 0,
            length,
        };
        let header = file.chunk(0).expect("memory").expect("a list hdrl");
        file.ffmpeg_streams(&header)
            .expect("reading memory cannot fail")
    }

    #[test]
    fn ffmpeg_sets_up_a_stream_for_each_header_but_padding_and_one_for_dv() {
        assert_eq!(ffmpeg_streams(&[*b"vids", *b"auds", *b"txts"]), 3);
        assert_eq!(ffmpeg_streams(&[*b"pads", *b"vids", *b"auds"]), 2);
        assert_eq!(ffmpeg_streams(&[*b"iavs", *b"auds"]), 1);
        assert_eq!(ffmpeg_streams(&[*b"vids", *b"iavs"]), 2);
    }

    /// An AVI file with a video and an audio stream, whose list `movi` starts at byte 176 and
    /// holds `chunks` from byte 188 on, and `after` follows it.
    fn avi_with(chunks: &[u8], after: &[u8]) -> Vec<u8> {
        let lists: Vec<u8> = [*b"vids", *b"auds"]
            .iter()
            .flat_map(|kind| {
                let strh = stored(*b"strh", &[kind.as_slice(), &[0; 52]].concat());
                stored(*b"LIST", &[b"strl".as_slice(), &strh].concat())
            })
            .collect();
        let header = stored(*b"LIST", &[b"hdrl".as_slice(), &lists].concat());
        let movi = stored(*b"LIST", &[b"movi".as_slice(), chunks].concat());
        stored(
            *b"RIFF",
            &[b"AVI ".as_slice(), &header, &movi, after].concat(),
        )
    }

    /// What [`contradiction`] gives for the video, stream 0, of `bytes`.
    fn walked(bytes: Vec<u8>) -> Option<String> {
        let length = u64::try_from(bytes.len()).expect("a short test file");
        Reader {
            file: BufReader::new(Cursor::new(bytes)),
            position: 0,
            length,
        }
        .contradiction()
        .expect("reading memory cannot fail")
    }

    #[test]
    fn chunks_ffmpeg_reads_in_order_contradict_nothing() {
        let rec = [b"rec ".as_slice(), &stored(*b"00db", &[0; 8])].concat();
        let chunks = [
            stored(*b"00dc", &[0; 8]),
            // A chunk of odd length and its padding, and the audio.
            stored(*b"01wb", &[0; 9]),
            stored(*b"JUNK", &[0; 40]),
            // JUNK chunks that hold a chunk of stream 0 with letters VLC does not know, one at an
            // odd offset, one without data, and one longer than the JUNK chunk.
            stored(*b"JUNK", &stored(*b"00\0\0", &[0; 8])),
            stored(*b"JUNK", &stored(*b"00zz", &[0; 8])),
            stored(*b"JUNK", &[&[0][..], &stored(*b"00dc", &[0; 8])].concat()),
            stored(*b"JUNK", &stored(*b"00dc", &[])),
            stored(*b"JUNK", &stored(*b"00dc", &[0; 8])[..12]),
            stored(*b"LIST", &rec),
            // An empty list.
            stored(*b"LIST", b"rec "),
            stored(*b"ix00", &[0; 24]),
        ]
        .concat();
        assert_eq!(walked(avi_with(&chunks, &[])), None);
        // The walk reaches a chunk after all of them, at byte 452.
        let after = [chunks.as_slice(), &stored(*b"02dc", &[0; 8])].concat();
        assert_eq!(
            walked(avi_with(&after, &[])).as_deref(),
            Some("the AVI chunk at byte 452 is named \"02dc\", which names no stream of the file")
        );
        // The last chunk without its byte of padding, which the list counts.
        let mut without_padding = avi_with(
            &[chunks.as_slice(), &stored(*b"00dc", &[0; 9])].concat(),
            &[],
        );
        without_padding.pop();
        assert_eq!(walked(without_padding), None);
        // seizurecheck stops at a list FFmpeg does not read into and at a change of palette FFmpeg
        // does not read whole, where FFmpeg looks for the next chunk byte by byte.
        let info = stored(*b"LIST", &[b"INFO".as_slice(), &[0; 8]].concat());
        let palette = stored(*b"00pc", &[0; 6]);
        for stop in [info, palette] {
            let chunks = [stop.as_slice(), &stored(*b"02dc", &[0; 8])].concat();
            assert_eq!(walked(avi_with(&chunks, &[])), None);
        }
    }

    #[test]
    fn a_list_movi_of_length_0_or_0xffffffff_reaches_to_the_end_of_the_file() {
        // A chunk named for no stream right after the list, at byte 204.
        let file = avi_with(&stored(*b"00dc", &[0; 8]), &stored(*b"02dc", &[0; 8]));
        assert_eq!(walked(file.clone()), None);
        for length in [0, u32::MAX] {
            let mut alone = avi_with(&stored(*b"00dc", &[0; 8]), &[]);
            alone[180..184].copy_from_slice(&length.to_le_bytes());
            assert_eq!(walked(alone), None, "{length}");
            let mut unstated = file.clone();
            unstated[180..184].copy_from_slice(&length.to_le_bytes());
            assert_eq!(
                walked(unstated),
                Some(
                    "the AVI chunk at byte 204 is named \"02dc\", which names no stream of the file"
                    .to_owned()
                ),
                "{length}"
            );
        }
    }

    #[test]
    fn a_chunk_named_for_no_stream_or_hidden_in_junk_is_said_with_its_byte() {
        let video = stored(*b"00dc", &[0; 8]);
        for (second, message) in [
            (
                stored(*b"02dc", &[0; 8]),
                "the AVI chunk at byte 204 is named \"02dc\", which names no stream of the file",
            ),
            (
                stored(*b"\x00\x01dc", &[0; 8]),
                "the AVI chunk at byte 204 is named \"\\x00\\x01dc\", which names no stream of \
                 the file",
            ),
            (
                stored(*b"00wc", &[0; 8]),
                "the AVI chunk at byte 204 is named \"00wc\", which FFmpeg does not read as a \
                 chunk of stream 0",
            ),
            (
                stored(*b"JUNK", &[&[0; 2][..], &video].concat()),
                "the JUNK chunk at byte 204 holds a chunk of stream 0 at byte 214",
            ),
            (
                stored(*b"JUNK", &stored(*b"00db", &[0; 8])),
                "the JUNK chunk at byte 204 holds a chunk of stream 0 at byte 212",
            ),
            // A chunk of the audio, one of stream 0 named as audio, which FFmpeg reads as one
            // of the video, and one with the letters `AC` VLC takes for video.
            (
                stored(*b"JUNK", &stored(*b"01wb", &[0; 8])),
                "the JUNK chunk at byte 204 holds a chunk of stream 1 at byte 212",
            ),
            (
                stored(*b"JUNK", &stored(*b"00wb", &[0; 8])),
                "the JUNK chunk at byte 204 holds a chunk of stream 0 at byte 212",
            ),
            (
                stored(*b"JUNK", &stored(*b"00AC", &[0; 8])),
                "the JUNK chunk at byte 204 holds a chunk of stream 0 at byte 212",
            ),
            // A change of palette, which changes the colours of the pictures after it.
            (
                stored(*b"JUNK", &stored(*b"00pc", &[0; 8])),
                "the JUNK chunk at byte 204 holds a chunk of stream 0 at byte 212",
            ),
        ] {
            let chunks = [video.as_slice(), &second].concat();
            assert_eq!(walked(avi_with(&chunks, &[])), Some(message.to_owned()));
        }
    }

    #[test]
    fn a_file_that_ends_inside_a_chunk_its_header_or_the_list_is_cut() {
        // Two chunks of 16 bytes, the second at byte 204; the file has 220 bytes.
        let video = stored(*b"00dc", &[0; 8]);
        let file = avi_with(&[video.as_slice(), &video].concat(), &[]);
        assert_eq!(file.len(), 220);
        assert_eq!(walked(file.clone()), None);
        let cut = |length: usize| walked(file[..length].to_vec());
        assert_eq!(
            cut(204),
            Some(
                "the file ends inside the AVI list movi at byte 176, which states 36 bytes and \
                 has 20"
                    .to_owned()
            )
        );
        for held in 1..8 {
            assert_eq!(
                cut(204 + held),
                Some(format!(
                    "the file ends inside the header of the AVI chunk at byte 204, after \
                         {held} of its 8 bytes"
                )),
                "{held}"
            );
        }
        for held in 0..8 {
            assert_eq!(
                cut(212 + held),
                Some(format!(
                    "the file ends inside the AVI chunk at byte 204, which states 8 bytes and \
                         has {held}"
                )),
                "{held}"
            );
        }
    }

    #[test]
    fn a_junk_chunk_longer_than_vlc_reads_is_not_searched() {
        // A JUNK chunk at byte 188 with a chunk of the video at its start, as long as VLC reads
        // with its header, 100,000,000 bytes, and 1 byte longer, followed by a chunk named for
        // no stream, which the walk goes on to.
        for (length, found) in [
            (
                99_999_992_u32,
                "the JUNK chunk at byte 188 holds a chunk of stream 0 at byte 196",
            ),
            (
                99_999_993,
                "the AVI chunk at byte 100000190 is named \"02dc\", which names no stream of the \
                 file",
            ),
        ] {
            let junk = [
                &b"JUNK"[..],
                &length.to_le_bytes(),
                &stored(*b"00dc", &[0; 8]),
            ]
            .concat();
            let mut file = avi_with(&junk, &[]);
            let junk_end =
                196 + usize::try_from(length).expect("fits") + usize::from(length % 2 == 1);
            file.resize(junk_end, 0);
            file.extend(stored(*b"02dc", &[0; 8]));
            let movi = u32::try_from(file.len() - 184).expect("fits");
            file[180..184].copy_from_slice(&movi.to_le_bytes());
            let riff = u32::try_from(file.len() - 8).expect("fits");
            file[4..8].copy_from_slice(&riff.to_le_bytes());
            assert_eq!(walked(file).as_deref(), Some(found), "{length}");
        }
    }

    #[test]
    fn a_chunk_that_reaches_past_the_list_movi_is_said_with_its_byte() {
        // The list states 36 bytes and ends at byte 220, where the second chunk of 16 bytes,
        // at byte 204, would end; the second chunk states 9 bytes, 1 more than the list holds.
        let video = stored(*b"00dc", &[0; 8]);
        let longer = [&b"00dc"[..], &9_u32.to_le_bytes(), &[0; 8]].concat();
        let chunks = [video.as_slice(), &longer].concat();
        let mut file = avi_with(&chunks, &[0; 2]);
        file[180..184].copy_from_slice(&36_u32.to_le_bytes());
        assert_eq!(
            walked(file),
            Some(
                "the AVI chunk at byte 204 states 9 bytes, which reach past the end of the list at \
                 byte 176, which states 36 bytes"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_list_inside_movi_shorter_than_its_type_or_than_its_chunks_is_said_with_its_byte() {
        let video = stored(*b"00dc", &[0; 8]);
        // Lists at byte 188 that state 2 and 3 bytes, whose type FFmpeg reads all the same, of a
        // type FFmpeg reads into or not, and a part `AVIX` of 3 bytes.
        for (name, length, kind, message) in [
            (
                b"LIST",
                2_u32,
                b"rec ",
                "the AVI list at byte 188 states 2 bytes, fewer than the 4 of its type",
            ),
            (
                b"LIST",
                3,
                b"rec ",
                "the AVI list at byte 188 states 3 bytes, fewer than the 4 of its type",
            ),
            (
                b"LIST",
                2,
                b"re\0\0",
                "the AVI list at byte 188 states 2 bytes, fewer than the 4 of its type",
            ),
            (
                b"RIFF",
                3,
                b"AVIX",
                "the AVI list at byte 188 states 3 bytes, fewer than the 4 of its type",
            ),
        ] {
            let short = [&name[..], &length.to_le_bytes(), kind, &video].concat();
            assert_eq!(
                walked(avi_with(&short, &[])).as_deref(),
                Some(message),
                "{message}"
            );
        }
        // An empty list of 4 bytes at byte 188 contradicts nothing: the walk goes on to the chunk
        // after it at byte 216, which names no stream.
        let empty = [
            &b"LIST"[..],
            &4_u32.to_le_bytes(),
            b"rec ",
            &video,
            &stored(*b"02dc", &[0; 8]),
        ]
        .concat();
        assert_eq!(
            walked(avi_with(&empty, &[])).as_deref(),
            Some("the AVI chunk at byte 216 is named \"02dc\", which names no stream of the file")
        );
        // A list `rec ` at byte 188 of 20 bytes, whose chunk at byte 200 states 9 bytes and has
        // 8 before the list ends, and a chunk after the list.
        let crossing = [&b"00dc"[..], &9_u32.to_le_bytes(), &[0; 8]].concat();
        let rec = [&b"LIST"[..], &20_u32.to_le_bytes(), b"rec ", &crossing].concat();
        let chunks = [rec.as_slice(), &[0; 2], &video].concat();
        assert_eq!(
            walked(avi_with(&chunks, &[])).as_deref(),
            Some(
                "the AVI chunk at byte 200 states 9 bytes, which reach past the end of the list at \
                 byte 188, which states 20 bytes"
            )
        );
        // A list `rec ` at byte 188 of 32 bytes that holds an empty one at byte 200 and a chunk
        // at byte 212 of 9 bytes, 1 more than the outer list has left.
        let empty = stored(*b"LIST", b"rec ");
        let outer = [
            &b"LIST"[..],
            &32_u32.to_le_bytes(),
            b"rec ",
            &empty,
            &crossing,
        ]
        .concat();
        let chunks = [outer.as_slice(), &[0; 2], &video].concat();
        assert_eq!(
            walked(avi_with(&chunks, &[])).as_deref(),
            Some(
                "the AVI chunk at byte 212 states 9 bytes, which reach past the end of the list at \
                 byte 188, which states 32 bytes"
            )
        );
    }

    #[test]
    fn the_innermost_list_bounds_a_chunk() {
        // A list `rec ` at byte 188 of 36 bytes around one at byte 200 of 20 bytes, whose chunk
        // at byte 212 states 9 bytes and has 8 before the inner list ends, and 12 before the
        // outer one ends.
        let crossing = [&b"00dc"[..], &9_u32.to_le_bytes(), &[0; 8]].concat();
        let inner = [&b"LIST"[..], &20_u32.to_le_bytes(), b"rec ", &crossing].concat();
        let outer = [
            &b"LIST"[..],
            &36_u32.to_le_bytes(),
            b"rec ",
            &inner,
            &[0; 4],
        ]
        .concat();
        assert_eq!(
            walked(avi_with(&outer, &[])).as_deref(),
            Some(
                "the AVI chunk at byte 212 states 9 bytes, which reach past the end of the list at \
                 byte 200, which states 20 bytes"
            )
        );
    }

    #[test]
    fn lists_inside_one_another_are_followed_16_deep() {
        // `depth` lists `rec ` inside one another from byte 188, each 12 bytes after the one
        // around it, the innermost holding a chunk of stream 0.
        let nested = |depth: usize| {
            (0..depth).fold(stored(*b"00dc", &[0; 8]), |inner, _| {
                stored(*b"LIST", &[b"rec ".as_slice(), &inner].concat())
            })
        };
        // The 16 lists end where the chunk of the video ends, and the walk goes on to the chunk
        // after them at byte 396, which names no stream.
        let after = stored(*b"02dc", &[0; 8]);
        assert_eq!(
            walked(avi_with(&[nested(16), after].concat(), &[])).as_deref(),
            Some("the AVI chunk at byte 396 is named \"02dc\", which names no stream of the file")
        );
        let refused = Some(
            "the AVI list at byte 380 lies inside 16 lists inside the list movi, and seizurecheck \
             follows lists only 16 deep",
        );
        assert_eq!(walked(avi_with(&nested(17), &[])).as_deref(), refused);
        // A list `INFO` as the 17th, which FFmpeg does not read into.
        let info = (0..16).fold(stored(*b"LIST", b"INFO"), |inner, _| {
            stored(*b"LIST", &[b"rec ".as_slice(), &inner].concat())
        });
        assert_eq!(walked(avi_with(&info, &[])).as_deref(), refused);
    }

    #[test]
    fn a_corrupt_packet_is_matched_to_the_chunk_the_file_ends_inside() {
        // Two chunks of 16 bytes, at bytes 188 and 204, their data 8 bytes later.
        let video = stored(*b"00dc", &[0; 8]);
        let file = avi_with(&[video.as_slice(), &video].concat(), &[]);
        let at = |length: usize, data: u64| {
            Reader {
                file: BufReader::new(Cursor::new(file[..length].to_vec())),
                position: 0,
                length: u64::try_from(length).expect("a short test file"),
            }
            .ends_inside_the_chunk_of(data)
            .expect("reading memory cannot fail")
        };
        assert_eq!(
            at(215, 212).as_deref(),
            Some("the file ends inside the AVI chunk at byte 204, which states 8 bytes and has 3")
        );
        assert_eq!(at(215, 196), None);
        assert_eq!(at(220, 212), None);
        assert_eq!(at(215, 4), None);
    }

    /// Whether FFmpeg reads a file otherwise from a pipe whose `RIFF` header gives the size
    /// `riff_size` and that holds a list `movi` of `chunks`, with one stream.
    fn read_otherwise_from_a_pipe(riff_size: u32, chunks: &[u8]) -> bool {
        let movi = stored(*b"LIST", &[b"movi".as_slice(), chunks].concat());
        let mut bytes = stored(*b"RIFF", &[b"AVI ".as_slice(), &movi].concat());
        bytes[4..8].copy_from_slice(&riff_size.to_le_bytes());
        let length = u64::try_from(bytes.len()).expect("a short test file");
        let mut file = Reader {
            file: BufReader::new(Cursor::new(bytes)),
            position: 0,
            length,
        };
        let riff = file.chunk(0).expect("memory").expect("a chunk RIFF");
        let movi = file.chunk(12).expect("memory").expect("a list movi");
        file.read_otherwise_from_a_pipe(&riff, &movi, 1)
            .expect("reading memory cannot fail")
    }

    #[test]
    fn a_chunk_longer_than_the_riff_size_is_read_otherwise_from_a_pipe() {
        let video = [stored(*b"00dc", &[0; 8]), stored(*b"00dc", &[0; 100])].concat();
        // From a pipe FFmpeg takes a chunk no longer than the size plus the 8 bytes of the header
        // RIFF.
        assert!(!read_otherwise_from_a_pipe(92, &video));
        assert!(read_otherwise_from_a_pipe(91, &video));
        assert!(!read_otherwise_from_a_pipe(0, &video));
    }

    #[test]
    fn a_chunk_ffmpeg_passes_over_counts_against_the_riff_size_too() {
        let junk = [stored(*b"JUNK", &[0; 100]), stored(*b"00dc", &[0; 8])].concat();
        assert!(!read_otherwise_from_a_pipe(92, &junk));
        assert!(read_otherwise_from_a_pipe(91, &junk));
    }

    #[test]
    fn a_list_rec_counts_against_the_riff_size_like_a_chunk() {
        // From a pipe FFmpeg searches a longer list byte by byte, by rules that can leave out
        // chunks in it. The list is 20 bytes long.
        let video = stored(*b"00dc", &[0; 8]);
        let rec = stored(*b"LIST", &[b"rec ".as_slice(), &video].concat());
        let chunks = [rec, video].concat();
        assert!(!read_otherwise_from_a_pipe(12, &chunks));
        assert!(read_otherwise_from_a_pipe(11, &chunks));
    }

    #[test]
    fn a_chunk_riff_is_walked_into_whatever_its_length() {
        // The chunk RIFF is 32 bytes long, and the list movi in it 20.
        let video = stored(*b"00dc", &[0; 8]);
        let movi = stored(*b"LIST", &[b"movi".as_slice(), &video].concat());
        let avix = stored(*b"RIFF", &[b"AVIX".as_slice(), &movi].concat());
        assert!(!read_otherwise_from_a_pipe(12, &avix));
        assert!(read_otherwise_from_a_pipe(11, &avix));
    }

    /// Whether FFmpeg acts on a window in the header of a chunk `RIFF` whose length is written
    /// as `length`, in a file of `file_length` bytes whose first `RIFF` chunk is `longest` bytes
    /// with its header, with one stream.
    fn ffmpeg_acts_inside_the_header(length: [u8; 4], file_length: u64, longest: u64) -> bool {
        let movi = stored(*b"LIST", b"movi");
        let mut avix = stored(*b"RIFF", &[b"AVIX".as_slice(), &movi].concat());
        avix[4..8].copy_from_slice(&length);
        let mut file = Reader {
            file: BufReader::new(Cursor::new(avix)),
            position: 0,
            length: file_length,
        };
        let riff = file.chunk(0).expect("memory").expect("a chunk RIFF");
        file.ffmpeg_acts_inside_the_header_of(&riff, longest, 1)
            .expect("reading memory cannot fail")
    }

    #[test]
    fn ffmpeg_acts_on_a_window_in_the_header_of_a_riff_chunk_that_passes_its_test() {
        // The window at byte 6 has the name "00AV", stream 0, and the length "IXLI",
        // 1,229,740,105 bytes. Its last byte is byte 13.
        let named_for_stream_0 = [0, 0, b'0', b'0'];
        let edge = 13 + 1_229_740_105;
        assert!(ffmpeg_acts_inside_the_header(named_for_stream_0, edge, 100));
        assert!(!ffmpeg_acts_inside_the_header(
            named_for_stream_0,
            edge - 1,
            100
        ));
        assert!(ffmpeg_acts_inside_the_header(
            named_for_stream_0,
            100,
            1_229_740_105
        ));
        assert!(!ffmpeg_acts_inside_the_header(
            named_for_stream_0,
            100,
            1_229_740_104
        ));
        // The window at byte 6 names stream 1, which a file of one stream does not have.
        assert!(!ffmpeg_acts_inside_the_header(
            [0, 0, b'0', b'1'],
            u64::MAX / 2,
            1 << 40
        ));
        // An ordinary length names no window FFmpeg acts on.
        assert!(!ffmpeg_acts_inside_the_header(
            [0, 0, 0, 0x40],
            u64::MAX / 2,
            1 << 40
        ));
    }

    #[test]
    fn ffmpeg_acts_on_a_window_named_for_one_of_its_streams_or_a_chunk_it_knows() {
        assert!(ffmpeg_acts_on(*b"00dc", 1));
        assert!(!ffmpeg_acts_on(*b"01dc", 1));
        assert!(ffmpeg_acts_on(*b"01dc", 2));
        assert!(ffmpeg_acts_on(*b"ix00", 1));
        assert!(!ffmpeg_acts_on(*b"ix01", 1));
        for known in [*b"JUNK", *b"idx1", *b"indx", *b"LIST"] {
            assert!(ffmpeg_acts_on(known, 0));
        }
        assert!(!ffmpeg_acts_on(*b"AVIX", 1));
    }

    #[test]
    fn a_search_counts_as_read_otherwise_where_a_longer_chunk_fits_after_it() {
        // FFmpeg searches each of these byte by byte, from a pipe and from the file alike, by
        // rules seizurecheck does not follow.
        let tail = stored(*b"00dc", &[0; 100]);
        for searched in [
            stored(*b"ABCD", &[0; 8]),
            stored(*b"01dc", &[0; 8]),
            stored(*b"00wc", &[0; 56]),
            stored(*b"LIST", b"INFO"),
            stored(*b"00pc", &[0, 1, 0, 0]),
        ] {
            // The search starts at byte 25 of a file of 24 + `searched` + 108 bytes. Up to this
            // size, a chunk there a byte longer than the size plus 8 ends within the file, and
            // FFmpeg takes it from the file.
            let edge = u32::try_from(searched.len()).expect("a short chunk") + 91;
            let chunks = [searched, tail.clone()].concat();
            assert!(read_otherwise_from_a_pipe(edge, &chunks));
            assert!(!read_otherwise_from_a_pipe(edge + 1, &chunks));
            assert!(!read_otherwise_from_a_pipe(0, &chunks));
        }
    }

    #[test]
    fn a_chunk_the_file_ends_inside_is_left_to_the_reading_of_a_cut_file() {
        let mut cut = stored(*b"00dc", &[0; 100]);
        cut.truncate(50);
        assert!(!read_otherwise_from_a_pipe(100, &cut));
        // A chunk longer than the size FFmpeg searches from the file as well.
        assert!(read_otherwise_from_a_pipe(1, &cut));
    }

    #[test]
    fn ffmpeg_finds_the_list_movi_inside_another_list_but_not_inside_info() {
        let header = stored(*b"LIST", b"hdrl");
        let movi = stored(
            *b"LIST",
            &[b"movi".as_slice(), &stored(*b"00dc", &[0; 8])].concat(),
        );
        let info = stored(*b"LIST", &[b"INFO".as_slice(), &movi].concat());
        let other = stored(*b"LIST", &[b"ABCD".as_slice(), &movi].concat());
        let inside = [b"AVI ".as_slice(), &header, &info, &other].concat();
        let bytes = stored(*b"RIFF", &inside);
        let length = u64::try_from(bytes.len()).expect("a short test file");
        let mut file = Reader {
            file: BufReader::new(Cursor::new(bytes)),
            position: 0,
            length,
        };
        let riff = file.chunk(0).expect("memory").expect("a chunk RIFF");
        let (header, movi) = file
            .ffmpeg_header_and_movi(&riff)
            .expect("reading memory cannot fail")
            .expect("a header and a list movi");
        assert_eq!(header.start, 12);
        let other_start = 24 + u64::try_from(info.len()).expect("a short list");
        assert_eq!(movi.start, other_start + 12);
    }

    /// A change of palette from the entry `first` on of `count` entries, with `extra` bytes after
    /// them.
    fn palette_change(first: u8, count: u8, entries: usize, extra: usize) -> Vec<u8> {
        let data = [vec![first, count, 0, 0], vec![0; 4 * entries + extra]].concat();
        stored(*b"01pc", &data)
    }

    #[test]
    fn a_change_of_palette_is_passed_over_only_where_ffmpeg_reads_it_whole() {
        let video = stored(*b"00dc", &[0; 8]);
        for (change, passed_over) in [
            (palette_change(0, 0, 256, 0), true),
            (palette_change(16, 2, 2, 0), true),
            (palette_change(16, 2, 2, 2), false),
            (palette_change(254, 3, 0, 0), true),
            (palette_change(0, 0, 256, 2), false),
        ] {
            let chunks = [change, video.clone()].concat();
            assert_eq!(stored_in_order(&chunks, &[]).is_some(), passed_over);
        }
    }

    /// Whether VLC finds a chunk of the stream 0 as it reads on past the chunk at `last_listed`
    /// in a file that is a list `movi` whose chunks are `chunks`.
    fn reads_on_past(chunks: &[u8], last_listed: u64) -> bool {
        let movi = stored(*b"LIST", &[b"movi".as_slice(), chunks].concat());
        let length = u64::try_from(movi.len()).expect("a short test file");
        let mut file = Reader {
            file: BufReader::new(Cursor::new(movi)),
            position: 0,
            length,
        };
        let movi = file.chunk(0).expect("memory").expect("a list movi");
        file.reads_on_past(last_listed, &movi, 0)
            .expect("reading memory cannot fail")
    }

    #[test]
    fn vlc_reads_on_from_the_last_chunk_listed_into_chunks_another_chunk_holds() {
        // The list `movi` holds a chunk of the video at byte 12, then a chunk `JUNK` at byte 28
        // whose data holds a chunk of audio at byte 36 and a chunk of the video after it.
        let junk = [stored(*b"01wb", &[0; 8]), stored(*b"00dc", &[0; 8])].concat();
        let chunks = [stored(*b"00dc", &[0; 8]), stored(*b"JUNK", &junk)].concat();
        assert!(!reads_on_past(&chunks, 12));
        assert!(reads_on_past(&chunks, 36));
    }

    #[test]
    fn vlc_reads_on_from_the_first_chunk_in_movi_where_the_last_listed_starts_before_it() {
        let chunks = stored(*b"00dc", &[0; 8]);
        assert!(reads_on_past(&chunks, 11));
        assert!(!reads_on_past(&chunks, 12));
    }

    /// A header `strh` of the type `kind` with the scale `scale` and the rate `rate`.
    fn strh(kind: [u8; 4], scale: u32, rate: u32) -> Vec<u8> {
        let mut strh = vec![0; STRH_LENGTH_VLC_READS];
        strh[..4].copy_from_slice(&kind);
        strh[STRH_SCALE_AT..STRH_SCALE_AT + 4].copy_from_slice(&scale.to_le_bytes());
        strh[STRH_RATE_AT..STRH_RATE_AT + 4].copy_from_slice(&rate.to_le_bytes());
        strh
    }

    #[test]
    fn vlc_keeps_video_and_audio_whose_scale_is_at_most_their_rate() {
        assert_eq!(
            vlc_kind(Some(&strh(*b"vids", 1, 25)), Some(&[])),
            Some(Kind::Video)
        );
        assert_eq!(
            vlc_kind(Some(&strh(*b"iavs", 25, 25)), Some(&[])),
            Some(Kind::Video)
        );
        assert_eq!(
            vlc_kind(Some(&strh(*b"auds", 1, 48_000)), Some(&[])),
            Some(Kind::Audio)
        );
    }

    #[test]
    fn vlc_leaves_out_a_stream_it_cannot_set_up() {
        assert_eq!(vlc_kind(Some(&strh(*b"vids", 26, 25)), Some(&[])), None);
        assert_eq!(vlc_kind(Some(&strh(*b"vids", 0, 25)), Some(&[])), None);
        assert_eq!(vlc_kind(Some(&strh(*b"vids", 1, 0)), Some(&[])), None);
        assert_eq!(vlc_kind(Some(&strh(*b"txts", 1, 25)), Some(&[])), None);
        assert_eq!(vlc_kind(Some(&strh(*b"vids", 1, 25)), None), None);
        assert_eq!(vlc_kind(None, Some(&[])), None);
        let short = strh(*b"vids", 1, 25);
        assert_eq!(
            vlc_kind(Some(&short[..STRH_LENGTH_VLC_READS - 1]), Some(&[])),
            None
        );
    }

    #[test]
    fn vlc_loads_an_entry_of_idx1_for_a_track_of_its_kind_or_of_no_kind_it_knows() {
        let tracks = [Kind::Video, Kind::Audio];
        assert!(is_loaded_by_vlc(*b"00dc", &tracks));
        assert!(is_loaded_by_vlc(*b"01wb", &tracks));
        assert!(is_loaded_by_vlc(*b"01xx", &tracks));
        assert!(!is_loaded_by_vlc(*b"00wb", &tracks));
        assert!(!is_loaded_by_vlc(*b"00tx", &tracks));
        assert!(!is_loaded_by_vlc(*b"02dc", &tracks));
        assert!(!is_loaded_by_vlc(*b"ix00", &tracks));
        assert!(is_loaded_by_vlc(
            *b"02tx",
            &[Kind::Video, Kind::Audio, Kind::Subtitles]
        ));
        assert!(is_loaded_by_vlc(
            *b"02sb",
            &[Kind::Video, Kind::Audio, Kind::Subtitles]
        ));
    }

    #[test]
    fn only_a_stream_vlc_leaves_out_before_the_video_numbers_it_otherwise() {
        assert!(numbers_as_ffmpeg(&[None], 0));
        assert!(numbers_as_ffmpeg(&[Some(Kind::Audio), None], 1));
        assert!(!numbers_as_ffmpeg(&[None, Some(Kind::Video)], 1));
        assert!(!numbers_as_ffmpeg(&[Some(Kind::Audio)], 2));
    }

    #[test]
    fn vlc_takes_a_video_stream_compressed_as_dxsb_for_subtitles() {
        let mut format = [0; STRF_COMPRESSION_AT + 4];
        format[STRF_COMPRESSION_AT..].copy_from_slice(b"DXSB");
        let vids = strh(*b"vids", 1, 25);
        assert_eq!(vlc_kind(Some(&vids), Some(&format)), Some(Kind::Subtitles));
        format[STRF_COMPRESSION_AT..].copy_from_slice(b"DXSA");
        assert_eq!(vlc_kind(Some(&vids), Some(&format)), Some(Kind::Video));
    }

    #[test]
    fn a_file_without_an_index_agrees_only_with_an_empty_index_of_ffmpeg() {
        let none = indexes(None, None);
        assert_eq!(none.check(&[]), Ok(()));
        assert_eq!(none.check(&[200]), Err(Disagreement::FfmpegAndVlc));
    }
}
