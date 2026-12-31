//! What seizurecheck reads from the boxes of an MP4 file itself.
//!
//! The length of a fragmented MP4. Check the box sizes separately from the duration, which
//! FFmpeg can derive from the fragments it sees. The movie-wide duration in `mehd` does not
//! establish the length of the selected video track.
//! Why: `docs/adr/0236-fragmented-mp4-box-sizes-show-cuts.md`. Without fragments, only an `mdat`
//! or `moof` box that does not fit shows a cut. Why:
//! `docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.
//!
//! The edit list of the video track, which seizurecheck applies to the frames itself. Why:
//! `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
//!
//! The composition times of the pictures of a fragmented file, in [`fragment_times`].
//!
//! The ICC profiles of an MP4, MOV or AVIF file, of which FFmpeg hands on one kind and the last, and those in the
//! header of a stream, which can come from a MOV file. Why:
//! `docs/adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md`,
//! `docs/adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md` and, for the `jp2h` box,
//! `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

use std::io::{self, Cursor, ErrorKind, Read, Seek, SeekFrom};
use std::ops::Range;

use crate::file_bytes::position_of;
use crate::icc::MOST_BYTES;
use crate::jpeg2000;
use crate::stated_length::Statement;

mod fragment_times;

pub(crate) use fragment_times::FragmentTimes;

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
            return cut_media_data(file, top, length);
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

/// What the boxes after a movie box without an `mvex` box state. A cut in the sound after the last
/// picture leaves every picture of the index in the file, but the `mdat` box no longer fits. Other
/// bytes that are no box say nothing about a cut: some tools write their own data after the last
/// box. Where there is a `moof` box all the same, the file counts as fragmented, because FFmpeg reads
/// what `mvex` holds in other boxes too. Why:
/// `docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.
fn cut_media_data<R: Read + Seek>(
    file: &mut R,
    mut boxes: Range<u64>,
    length: u64,
) -> io::Result<Statement> {
    let mut fragmented = false;
    loop {
        match BoxHeader::next(file, &mut boxes, length) {
            Ok(Some(header)) => fragmented |= &header.kind == b"moof",
            Ok(None) if fragmented => return Ok(Statement::Unstated),
            Ok(None) => return Ok(Statement::Unchecked),
            Err(error) if error.kind() == ErrorKind::InvalidData => {
                let kind = kind_of_misfit(file, &boxes)?;
                return if fragmented || matches!(kind.as_ref(), Some(b"mdat" | b"moof")) {
                    Err(error)
                } else {
                    Ok(Statement::Unchecked)
                };
            }
            Err(error) => return Err(error),
        }
    }
}

/// The type of the box at the start of `bytes`, which [`BoxHeader::next`] found not to fit, or
/// `None` when they are too few to hold one.
fn kind_of_misfit<R: Read + Seek>(file: &mut R, bytes: &Range<u64>) -> io::Result<Option<[u8; 4]>> {
    if bytes.end - bytes.start < 8 {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(bytes.start + 4))?;
    let mut kind = [0; 4];
    file.read_exact(&mut kind)?;
    Ok(Some(kind))
}

#[derive(Debug)]
struct BoxHeader {
    kind: [u8; 4],
    start: u64,
    body: u64,
    end: u64,
}

impl BoxHeader {
    fn body(&self) -> Range<u64> {
        self.body..self.end
    }

    /// The body after its first `bytes`, empty when it is no longer than that.
    fn after(&self, bytes: u64) -> Range<u64> {
        self.body.saturating_add(bytes).min(self.end)..self.end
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
            0 if length == IN_A_HEADER => {
                return Err(invalid(format!(
                    "the MP4 box at byte {at} of the stream header has the size 0, which only the last box of a \
                     file can have"
                )));
            }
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
            start: at,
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

/// The edit list of one track as the file stores it (`elst`, ISO/IEC 14496-12, 8.6.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredEditList {
    /// The ticks per second of the movie (`mvhd`), the unit of an edit's duration.
    pub(crate) movie_timescale: u32,
    /// The ticks per second of the track's media (`mdhd`), the unit of an edit's media time.
    pub(crate) media_timescale: u32,
    /// Whether the flags of the box say that the edit list repeats.
    pub(crate) repeats: bool,
    /// The edits in the order of the box.
    pub(crate) edits: Vec<StoredEdit>,
}

/// One entry of an edit list, as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StoredEdit {
    /// How long the edit lasts, in ticks of the movie.
    pub(crate) duration: u64,
    /// Where in the media the edit starts, in ticks of the media, or -1 for an empty edit.
    pub(crate) media_time: i64,
    /// The integer part of the rate the media plays at.
    pub(crate) rate_integer: i16,
    /// The fraction part of that rate, in 65,536ths.
    pub(crate) rate_fraction: i16,
}

/// The edits of an edit list box and whether it repeats.
type Entries = (bool, Vec<StoredEdit>);

/// The edit list of the track whose `tkhd` box holds `track_id`, the number FFmpeg gives the
/// stream as its `id`. `None` when the track has no edit list or one without an entry: FFmpeg
/// then applies none either. A file without such a track in its `moov` box is an error: FFmpeg also
/// reads a track that a wrong size leaves outside that box. The stream of a still HEIF or AVIF image
/// has no track, because the `meta` box holds the picture, so `None` where the stream
/// `can_be_an_image` and the file has that box. Why:
/// `docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.
pub(crate) fn edit_list<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
    can_be_an_image: bool,
) -> io::Result<Option<StoredEditList>> {
    let movie = find_box(file, &mut (0..length), length, *b"moov")?;
    let mut movie_timescale = None;
    let mut found = None;
    let mut boxes = movie.map_or(0..0, |movie| movie.body());
    while let Some(header) = BoxHeader::next(file, &mut boxes, length)? {
        match &header.kind {
            b"mvhd" if movie_timescale.is_none() => {
                movie_timescale = Some(timescale(file, &header)?);
            }
            // FFmpeg inflates a compressed movie header and finds the tracks in it.
            b"cmov" => {
                return Err(invalid(
                    "the MP4 moov box is compressed, and seizurecheck does not read the edit list in it"
                        .to_owned(),
                ));
            }
            b"trak" => {
                let Some(track) = track(file, &header, length, track_id)? else {
                    continue;
                };
                if found.replace(track).is_some() {
                    return Err(invalid(format!(
                        "the MP4 file has two tracks with the number {track_id}"
                    )));
                }
            }
            _ => {}
        }
    }
    let Some((media_timescale, entries)) = found else {
        if can_be_an_image && find_box(file, &mut (0..length), length, *b"meta")?.is_some() {
            return Ok(None);
        }
        return Err(invalid(format!(
            "FFmpeg reads the video from the track {track_id}, and the MP4 file has no moov box with that track"
        )));
    };
    let Some((repeats, edits)) = entries else {
        return Ok(None);
    };
    let movie_timescale =
        movie_timescale.ok_or_else(|| invalid("the MP4 moov box has no mvhd box".to_owned()))?;
    Ok(Some(StoredEditList {
        movie_timescale,
        media_timescale,
        repeats,
        edits,
    }))
}

/// The media timescale and the edit list of a `trak` box whose `tkhd` box holds `track_id`, or
/// `None` for another track.
fn track<R: Read + Seek>(
    file: &mut R,
    track: &BoxHeader,
    length: u64,
    track_id: u32,
) -> io::Result<Option<(u32, Option<Entries>)>> {
    let missing = |kind: &str| invalid(format!("an MP4 trak box has no {kind} box"));
    let header =
        find_box(file, &mut track.body(), length, *b"tkhd")?.ok_or_else(|| missing("tkhd"))?;
    // The track number follows the version, the flags and two times.
    let id_at = after_two_times(file, &header)?;
    if u32::from_be_bytes(read_at(file, &header, id_at)?) != track_id {
        return Ok(None);
    }
    let media =
        find_box(file, &mut track.body(), length, *b"mdia")?.ok_or_else(|| missing("mdia"))?;
    let media_header =
        find_box(file, &mut media.body(), length, *b"mdhd")?.ok_or_else(|| missing("mdhd"))?;
    let media_timescale = timescale(file, &media_header)?;
    let mut lists = Vec::new();
    let mut boxes = track.body();
    while let Some(edits) = find_box(file, &mut boxes, length, *b"edts")? {
        let mut inside = edits.body();
        while let Some(list) = find_box(file, &mut inside, length, *b"elst")? {
            lists.push(list);
        }
    }
    let entries = match lists.as_slice() {
        [] => None,
        [list] => entries(file, list)?,
        _ => {
            return Err(invalid(format!(
                "the MP4 track {track_id} has {} edit lists",
                lists.len()
            )));
        }
    };
    Ok(Some((media_timescale, entries)))
}

/// The entries of an `elst` box, `None` when it has none.
fn entries<R: Read + Seek>(file: &mut R, list: &BoxHeader) -> io::Result<Option<Entries>> {
    let [version, _, _, flags] = read_at(file, list, 0)?;
    let count = u64::from(u32::from_be_bytes(read_at(file, list, 4)?));
    let entry_bytes: u64 = match version {
        0 => 12,
        1 => 20,
        _ => {
            return Err(invalid(format!(
                "an MP4 elst box has the version {version}, which seizurecheck does not read"
            )));
        }
    };
    let held = list.end - list.body - 8;
    if count.checked_mul(entry_bytes) != Some(held) {
        return Err(invalid(format!(
            "an MP4 elst box states {count} edits and holds {held} bytes for them"
        )));
    }
    if count == 0 {
        return Ok(None);
    }
    let mut edits = Vec::new();
    for index in 0..count {
        let at = 8 + index * entry_bytes;
        let (duration, media_time, rate_at) = if version == 1 {
            (
                u64::from_be_bytes(read_at(file, list, at)?),
                i64::from_be_bytes(read_at(file, list, at + 8)?),
                at + 16,
            )
        } else {
            (
                u64::from(u32::from_be_bytes(read_at(file, list, at)?)),
                i64::from(i32::from_be_bytes(read_at(file, list, at + 4)?)),
                at + 8,
            )
        };
        let [integer_high, integer_low, fraction_high, fraction_low] =
            read_at(file, list, rate_at)?;
        edits.push(StoredEdit {
            duration,
            media_time,
            rate_integer: i16::from_be_bytes([integer_high, integer_low]),
            rate_fraction: i16::from_be_bytes([fraction_high, fraction_low]),
        });
    }
    Ok(Some((flags & 1 == 1, edits)))
}

/// The version of a full box.
fn version<R: Read + Seek>(file: &mut R, header: &BoxHeader) -> io::Result<u8> {
    let [version] = read_at(file, header, 0)?;
    Ok(version)
}

/// The timescale of an `mvhd` or `mdhd` box. Both store it after the version, the flags and two
/// times.
fn timescale<R: Read + Seek>(file: &mut R, header: &BoxHeader) -> io::Result<u32> {
    let at = after_two_times(file, header)?;
    Ok(u32::from_be_bytes(read_at(file, header, at)?))
}

/// Where the field after the version, the flags and two times starts in a `tkhd`, `mvhd` or
/// `mdhd` box. Version 1 stores the times in 64 bits each, version 0 in 32; another version may
/// lay the box out otherwise.
fn after_two_times<R: Read + Seek>(file: &mut R, header: &BoxHeader) -> io::Result<u64> {
    match version(file, header)? {
        0 => Ok(12),
        1 => Ok(20),
        other => Err(invalid(format!(
            "an MP4 {} box has the version {other}, which seizurecheck does not read",
            String::from_utf8_lossy(&header.kind)
        ))),
    }
}

/// Whether a `trun` box of the track whose `tfhd` box holds `track_id` gives a sample a negative
/// composition offset. FFmpeg reads every offset as a signed number, whatever the version of
/// the box, and then moves the times of the fragments' samples later by the largest negative
/// offset it has read so far (`mov_read_trun` in `libavformat/mov.c`), with `ignore_editlist`
/// too. Why: `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
pub(crate) fn negative_composition_offset<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
) -> io::Result<bool> {
    visit_fragments(file, length, &mut |file, fragment| {
        fragment_has_negative_offset(file, fragment, length, track_id)
    })
}

/// Hands `visit` each `moof` box in the order of the file until it returns `true`, and gives
/// whether it did.
///
/// Top-level bytes that are no box end FFmpeg's search (`mov_read_default`). It can still read a
/// fragment there, so every `moof` box after them counts too, and one that cannot be read is an
/// error. FFmpeg reads no sample of a fragment without a `trex` box, so in a file without one the
/// search ends there. [`statement`] tells whether the file is cut. Why:
/// `docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.
fn visit_fragments<R: Read + Seek>(
    file: &mut R,
    length: u64,
    visit: &mut impl FnMut(&mut R, &BoxHeader) -> io::Result<bool>,
) -> io::Result<bool> {
    let mut top = 0..length;
    loop {
        let fragment = match find_box(file, &mut top, length, *b"moof") {
            Ok(Some(fragment)) => fragment,
            Ok(None) => break,
            Err(error) if error.kind() == ErrorKind::InvalidData => {
                // `top` still starts at the box that does not fit.
                return Ok(reads_fragments(file, &top, length)?
                    && visit_fragments_after_damage(file, top, length, visit)?);
            }
            Err(error) => return Err(error),
        };
        if visit(file, &fragment)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the file holds a `trex` box outside the media data before `misfit`, or anywhere in
/// `misfit`, which starts with the first top-level box that does not fit. FFmpeg reads a `trex` box
/// wherever it finds it, also outside `mvex`.
fn reads_fragments<R: Read + Seek>(
    file: &mut R,
    misfit: &Range<u64>,
    length: u64,
) -> io::Result<bool> {
    let mut before = 0..misfit.start;
    while let Some(header) = BoxHeader::next(file, &mut before, length)? {
        if &header.kind != b"mdat" && position_of(file, header.body(), *b"trex")?.is_some() {
            return Ok(true);
        }
        if &header.kind == b"trex" {
            return Ok(true);
        }
    }
    Ok(position_of(file, misfit.clone(), *b"trex")?.is_some())
}

/// Hands `visit` the fragments in `bytes`, which start with a box that does not fit. FFmpeg reads
/// the `trun` boxes before the cut in a cut `moof` box, and an index of the fragments (`sidx`)
/// takes it to those behind a box with a wrong size.
fn visit_fragments_after_damage<R: Read + Seek>(
    file: &mut R,
    bytes: Range<u64>,
    length: u64,
    visit: &mut impl FnMut(&mut R, &BoxHeader) -> io::Result<bool>,
) -> io::Result<bool> {
    // The size of a box comes before its type.
    let mut types = bytes.start + 4..bytes.end;
    while let Some(at) = position_of(file, types.clone(), *b"moof")? {
        types.start = at + 4;
        if let Some(fragment) = BoxHeader::next(file, &mut (at - 4..length), length)?
            && visit(file, &fragment)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a `moof` box gives a sample of the track a negative composition offset.
fn fragment_has_negative_offset<R: Read + Seek>(
    file: &mut R,
    fragment: &BoxHeader,
    length: u64,
    track_id: u32,
) -> io::Result<bool> {
    let mut fragment_boxes = fragment.body();
    while let Some(track) = find_box(file, &mut fragment_boxes, length, *b"traf")? {
        let header = find_box(file, &mut track.body(), length, *b"tfhd")?
            .ok_or_else(|| invalid("an MP4 traf box has no tfhd box".to_owned()))?;
        if u32::from_be_bytes(read_at(file, &header, 4)?) != track_id {
            continue;
        }
        let mut runs = track.body();
        while let Some(run) = find_box(file, &mut runs, length, *b"trun")? {
            if run_has_negative_offset(file, &run)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether a `trun` box gives a sample a negative composition offset.
fn run_has_negative_offset<R: Read + Seek>(file: &mut R, run: &BoxHeader) -> io::Result<bool> {
    let [_, _, present, _] = read_at(file, run, 0)?;
    if present & RunHeader::OFFSETS == 0 {
        return Ok(false);
    }
    let header = RunHeader::read(file, run)?;
    file.seek(SeekFrom::Start(header.samples.start))?;
    let mut sample = vec![0; usize::try_from(header.sample_bytes()).unwrap_or(16)];
    for _ in 0..header.count {
        file.read_exact(&mut sample)?;
        // The offset is the last field, and its highest bit the sign.
        if sample[sample.len() - 4] & 0x80 != 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What a `trun` box states before its samples (ISO/IEC 14496-12, 8.8.8).
#[derive(Debug)]
struct RunHeader {
    count: u64,
    /// Where the samples start, counted from the base the track fragment states.
    data_offset: i32,
    /// Which fields each sample stores, each in 4 bytes and in this order: [`Self::DURATIONS`],
    /// [`Self::SIZES`], [`Self::FLAGS`] and [`Self::OFFSETS`].
    present: u8,
    /// Where the file holds the fields of the samples.
    samples: Range<u64>,
}

impl RunHeader {
    const DURATIONS: u8 = 0x01;
    const SIZES: u8 = 0x02;
    const FLAGS: u8 = 0x04;
    const OFFSETS: u8 = 0x08;

    fn read<R: Read + Seek>(file: &mut R, run: &BoxHeader) -> io::Result<Self> {
        let [_, _, present, flags] = read_at(file, run, 0)?;
        let count = u64::from(u32::from_be_bytes(read_at(file, run, 4)?));
        // A data offset (0x1) and the flags of the first sample (0x4) may follow the count.
        let has_data_offset = flags & 0x01 != 0;
        let first_sample = 8 + 4 * u64::from(has_data_offset) + 4 * u64::from((flags >> 2) & 0x01);
        let mut header = Self {
            count,
            data_offset: 0,
            present,
            samples: 0..0,
        };
        let held = run.end - run.body;
        let needed = count
            .checked_mul(header.sample_bytes())
            .and_then(|samples| samples.checked_add(first_sample))
            .filter(|needed| *needed <= held)
            .ok_or_else(|| {
                invalid(format!(
                    "an MP4 trun box states {count} samples and holds {held} bytes"
                ))
            })?;
        if has_data_offset {
            header.data_offset = i32::from_be_bytes(read_at(file, run, 8)?);
        }
        header.samples = run.body + first_sample..run.body + needed;
        Ok(header)
    }

    /// How many bytes the fields of one sample take.
    fn sample_bytes(&self) -> u64 {
        4 * u64::from((self.present & 0x0f).count_ones())
    }
}

/// What the sample table of a track states about how long its samples last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SampleDurations {
    /// Every one of the `samples` samples lasts `delta` ticks of the media, which has
    /// `timescale` ticks a second.
    Equal {
        delta: u32,
        timescale: u32,
        samples: u64,
    },
    /// Some samples last `one` ticks and others `other` ticks.
    Several { one: u32, other: u32 },
    /// The table contradicts itself, which no tool writes: the text says how.
    Damaged(String),
    /// The table states no duration: it has no `stts` entry or no sample, or the movie is
    /// fragmented, so that its fragments state the durations.
    Unstated,
}

/// The media timescale and the sample table (`stbl`) of a `trak` box whose `tkhd` box holds
/// `track_id`, or `None` for another track.
fn sample_table<R: Read + Seek>(
    file: &mut R,
    track: &BoxHeader,
    length: u64,
    track_id: u32,
) -> io::Result<Option<(u32, BoxHeader)>> {
    let header = find_box(file, &mut track.body(), length, *b"tkhd")?
        .ok_or_else(|| missing_in_track("tkhd"))?;
    let id_at = after_two_times(file, &header)?;
    if u32::from_be_bytes(read_at(file, &header, id_at)?) != track_id {
        return Ok(None);
    }
    let media = find_box(file, &mut track.body(), length, *b"mdia")?
        .ok_or_else(|| missing_in_track("mdia"))?;
    let media_header = find_box(file, &mut media.body(), length, *b"mdhd")?
        .ok_or_else(|| missing_in_track("mdhd"))?;
    let timescale = timescale(file, &media_header)?;
    let information = find_box(file, &mut media.body(), length, *b"minf")?
        .ok_or_else(|| missing_in_track("minf"))?;
    let samples = find_box(file, &mut information.body(), length, *b"stbl")?
        .ok_or_else(|| missing_in_track("stbl"))?;
    Ok(Some((timescale, samples)))
}

fn missing_in_track(kind: &str) -> io::Error {
    invalid(format!("an MP4 trak box has no {kind} box"))
}

/// Whether the track whose `tkhd` box holds `track_id` has one sample description (`stsd`,
/// ISO/IEC 14496-12:2015, 8.5.2). With more, its samples can differ in what describes them.
pub(crate) fn has_one_sample_description<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
) -> io::Result<bool> {
    let mut top = 0..length;
    let Some(movie) = find_box(file, &mut top, length, *b"moov")? else {
        return Ok(false);
    };
    let mut boxes = movie.body();
    while let Some(trak) = find_box(file, &mut boxes, length, *b"trak")? {
        let Some((_, samples)) = sample_table(file, &trak, length, track_id)? else {
            continue;
        };
        let descriptions =
            only_box(file, &samples, length, *b"stsd")?.ok_or_else(|| missing_in_track("stsd"))?;
        // The count follows the version and the flags.
        return Ok(u32::from_be_bytes(read_at(file, &descriptions, 4)?) == 1);
    }
    Ok(false)
}

/// How long the samples of the track whose `tkhd` box holds `track_id` last, as its time-to-sample
/// box states (`stts`, ISO/IEC 14496-12:2015, 8.6.1.2).
pub(crate) fn sample_durations<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
) -> io::Result<SampleDurations> {
    let mut top = 0..length;
    let Some(movie) = find_box(file, &mut top, length, *b"moov")? else {
        return Ok(SampleDurations::Unstated);
    };
    // The table of a fragmented movie times the samples before the first fragment, and the
    // fragments time theirs: it is checked all the same, and states no duration.
    let fragmented = find_box(file, &mut movie.body(), length, *b"mvex")?.is_some();
    let mut boxes = movie.body();
    let mut found = None;
    while let Some(trak) = find_box(file, &mut boxes, length, *b"trak")? {
        let Some((timescale, samples)) = sample_table(file, &trak, length, track_id)? else {
            continue;
        };
        let table =
            only_box(file, &samples, length, *b"stts")?.ok_or_else(|| missing_in_track("stts"))?;
        let sizes = sample_sizes(file, &samples, length)?;
        let stored = match stored_samples(file, &sizes)? {
            Ok(stored) => stored,
            Err(damage) => return Ok(SampleDurations::Damaged(damage)),
        };
        if found.replace((timescale, table, stored)).is_some() {
            return Err(invalid(format!(
                "the MP4 file has two tracks with the number {track_id}"
            )));
        }
    }
    let Some((timescale, table, stored)) = found else {
        return Ok(SampleDurations::Unstated);
    };
    let count = match time_entries(file, &table)? {
        Ok(count) => count,
        Err(damage) => return Ok(SampleDurations::Damaged(damage)),
    };
    let mut first = None;
    let mut several = None;
    let mut total = 0;
    // The entries fill the rest of the box, as checked above. Read in turn they cost one seek
    // in all; a phone video of two hours holds hundreds of thousands of them.
    file.seek(SeekFrom::Start(table.body + 8))?;
    for _ in 0..count {
        let mut entry = [0; 8];
        file.read_exact(&mut entry)?;
        let [samples, delta] = [&entry[..4], &entry[4..]]
            .map(|bytes| u32::from_be_bytes(bytes.try_into().expect("four bytes")));
        total += u64::from(samples);
        if samples == 0 {
            continue;
        }
        match first {
            None => first = Some(delta),
            Some(one) if one != delta && several.is_none() => {
                several = Some(SampleDurations::Several { one, other: delta });
            }
            Some(_) => {}
        }
    }
    // The count comes first: a table that times another number of samples than the track holds
    // is damaged, whatever durations it gives.
    if total != stored {
        return Ok(SampleDurations::Damaged(format!(
            "the sample table of the video track times {total} pictures and holds {stored}"
        )));
    }
    if fragmented {
        return Ok(SampleDurations::Unstated);
    }
    Ok(several.unwrap_or_else(|| {
        first.map_or(SampleDurations::Unstated, |delta| SampleDurations::Equal {
            delta,
            timescale,
            samples: total,
        })
    }))
}

/// What the sample entries of a video state about its colours.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct EntryColours {
    pub(crate) profile: Option<Vec<u8>>,
    /// The numbers of the primaries and the transfer function in each `colr` box of the type `nclc` or `nclx`
    /// (ISO/IEC 14496-12:2015, 12.1.5) of the entries that are the header of a stream. FFmpeg reads those of
    /// the other entries itself.
    pub(crate) tags_in_headers: Vec<[u16; 2]>,
}

impl EntryColours {
    /// These colours and `others` of the same video. Two profiles that differ are an error.
    pub(crate) fn with(mut self, others: Self) -> io::Result<Self> {
        self.profile = match (self.profile, others.profile) {
            (Some(one), Some(other)) if one != other => {
                return Err(invalid("the file has more than one ICC profile".to_owned()));
            }
            (one, other) => one.or(other),
        };
        self.tags_in_headers.extend(others.tags_in_headers);
        Ok(self)
    }
}

/// The colours that the sample entries of the track state whose `tkhd` box holds `track_id`. The ICC profile is
/// the `colr` box of the type `prof` or `rICC` (ISO/IEC 14496-12:2015, 12.1.5), or the profile in the header of
/// the stream. That header is the `jp2h` box of JPEG 2000, what an MP4 file holds in its `esds` box, or what
/// FFmpeg copied to the entry, see [`colours_in_header`]. A copied sample entry and an `esds` box may repeat the
/// profile of the entry around them. Any other two profiles in one entry, and entries that differ, are an error, as
/// nothing says which colours all pictures have.
pub(crate) fn colours_of_the_track<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
    codec: HeaderCodec,
) -> io::Result<EntryColours> {
    /// The version and flags of an `stsd` box, and how many entries it holds.
    const DESCRIPTION_HEADER: u64 = 8;

    let mut of_the_track: Option<Option<Vec<u8>>> = None;
    let mut tags_in_headers = Vec::new();
    let mut top = 0..length;
    let Some(movie) = find_box(file, &mut top, length, *b"moov")? else {
        return Ok(EntryColours::default());
    };
    let mut boxes = movie.body();
    while let Some(trak) = find_box(file, &mut boxes, length, *b"trak")? {
        let Some((_, samples)) = sample_table(file, &trak, length, track_id)? else {
            continue;
        };
        let descriptions = find_box(file, &mut samples.body(), length, *b"stsd")?
            .ok_or_else(|| missing_in_track("stsd"))?;
        let count = u32::from_be_bytes(read_at(file, &descriptions, 4)?);
        let mut entries = descriptions.after(DESCRIPTION_HEADER);
        for _ in 0..count {
            let Some(entry) = BoxHeader::next(file, &mut entries, length)? else {
                break;
            };
            let properties = entry.after(VISUAL_ENTRY + palette_bytes(file, &entry)?);
            let of_the_entry = colours_among(file, length, &properties, codec, 0)?;
            tags_in_headers.extend(of_the_entry.tags_in_headers);
            let profile = of_the_entry.profile;
            if *of_the_track.get_or_insert_with(|| profile.clone()) != profile {
                return Err(invalid(
                    "the sample entries of the file do not all have the same ICC profile"
                        .to_owned(),
                ));
            }
        }
    }
    Ok(EntryColours {
        profile: of_the_track.flatten(),
        tags_in_headers,
    })
}

/// The codec of a video, as far as it decides what the header of the stream is.
#[derive(Clone, Copy)]
pub(crate) struct HeaderCodec<'a> {
    /// Whether FFmpeg reads this codec from a sample entry of the type in a MOV file.
    pub(crate) names_the_codec: &'a dyn Fn([u8; 4]) -> bool,
    pub(crate) jpeg_2000: bool,
}

impl HeaderCodec<'_> {
    /// The sample entry of a MOV file that the `header` of a stream is, or `None` where the header is
    /// something else. A Matroska track with the codec name `V_QUICKTIME` has such a header. FFmpeg's Matroska
    /// writer knows it by its type. A `jp2h` box also starts with its length and a type.
    fn entry_in(self, header: &[u8]) -> Option<BoxHeader> {
        /// The size and the type of the entry.
        const START: u64 = 8;

        let kind = *header.get(4..)?.first_chunk::<4>()?;
        let end = header.len() as u64;
        (end >= START + VISUAL_ENTRY && (self.names_the_codec)(kind)).then_some(BoxHeader {
            kind,
            start: 0,
            body: START,
            end,
        })
    }
}

/// The length of a header that is a sample entry, as the search for its boxes takes it. The header has no end
/// of a file, up to which a box of the size 0 reaches.
const IN_A_HEADER: u64 = u64::MAX;

/// Where the boxes of `entry` are in `header`, in which [`HeaderCodec::entry_in`] found it.
fn properties_in_header(header: &mut Cursor<&[u8]>, entry: &BoxHeader) -> io::Result<Range<u64>> {
    let mut before = VISUAL_ENTRY + palette_bytes(header, entry)?;
    // FFmpeg's Matroska writer puts four bytes of 0 before the boxes of an entry it makes.
    if read_at(header, entry, before).is_ok_and(|bytes: [u8; 4]| bytes == [0; 4]) {
        before += 4;
    }
    Ok(entry.after(before))
}

/// The colours that the `header` of a stream of this `codec` states: those of the sample entry the header is, or
/// the profile in the `jp2h` box of JPEG 2000.
pub(crate) fn colours_in_header(header: &[u8], codec: HeaderCodec) -> io::Result<EntryColours> {
    colours_in_header_inside(header, codec, 0)
}

/// [`colours_in_header`] for a header that stands inside `around` sample entries.
fn colours_in_header_inside(
    header: &[u8],
    codec: HeaderCodec,
    around: u32,
) -> io::Result<EntryColours> {
    /// Each copy from MOV to Matroska and back can put the entry inside another one. More than a few are no
    /// real file, and following them without end would use up the stack.
    const MOST_AROUND: u32 = 8;

    let Some(entry) = codec.entry_in(header) else {
        let mut colours = EntryColours::default();
        if codec.jpeg_2000 {
            colours.profile = profile_of_jpeg_2000(header)?;
        }
        return Ok(colours);
    };
    if around > MOST_AROUND {
        return Err(invalid(format!(
            "a sample entry of the file stands inside more than {MOST_AROUND} others"
        )));
    }
    let mut file = Cursor::new(header);
    let properties = properties_in_header(&mut file, &entry)?;
    colours_among(&mut file, IN_A_HEADER, &properties, codec, around)
}

fn profile_of_jpeg_2000(boxes: &[u8]) -> io::Result<Option<Vec<u8>>> {
    match jpeg2000::icc_profile(boxes) {
        Ok(profile) => Ok(profile.map(<[u8]>::to_vec)),
        Err(unsettled) => Err(invalid(unsettled.to_string())),
    }
}

/// The colours among the boxes of one sample entry, which stands inside `around` others. See
/// [`colours_of_the_track`].
fn colours_among<R: Read + Seek>(
    file: &mut R,
    length: u64,
    properties: &Range<u64>,
    codec: HeaderCodec,
    around: u32,
) -> io::Result<EntryColours> {
    let mut profiles = Vec::new();
    let mut in_copies = Vec::new();
    let mut tags_in_headers = Vec::new();
    let mut colours = properties.clone();
    while let Some(colour) = next_property(file, &mut colours, length, |kind| kind == *b"colr")? {
        match &read_at::<_, 4>(file, &colour, 0)? {
            b"prof" | b"rICC" => profiles.push(content(file, &colour.after(4))?),
            b"nclc" | b"nclx" if length == IN_A_HEADER => {
                let [primaries, primaries_low, transfer, transfer_low] = read_at(file, &colour, 4)?;
                tags_in_headers.push([
                    u16::from_be_bytes([primaries, primaries_low]),
                    u16::from_be_bytes([transfer, transfer_low]),
                ]);
            }
            _ => {}
        }
    }
    if codec.jpeg_2000 {
        let mut headers = properties.clone();
        while let Some(header) = next_property(file, &mut headers, length, |kind| kind == *b"jp2h")?
        {
            not_cut(&header.body())?;
            profiles.extend(profile_of_jpeg_2000(&content(file, &header.body())?)?);
        }
    }
    let mut headers = properties.clone();
    while let Some(copied) = next_property(file, &mut headers, length, |kind| {
        [*b"glbl", *b"esds"].contains(&kind) || (codec.names_the_codec)(kind)
    })? {
        let described = copied.kind == *b"esds";
        // For `AVUI` and `SVQ3`, FFmpeg's MOV writer puts no `glbl` box around the header.
        let bytes = if described || copied.kind == *b"glbl" {
            copied.body()
        } else {
            copied.start..copied.end
        };
        let read = content(file, &bytes)?;
        let header: &[u8] = if described {
            header_in_descriptors(&read).unwrap_or_default()
        } else {
            &read
        };
        let is_an_entry = codec.entry_in(header).is_some();
        if is_an_entry || codec.jpeg_2000 {
            not_cut(&bytes)?;
        }
        let found = colours_in_header_inside(header, codec, around + 1)?;
        tags_in_headers.extend(found.tags_in_headers);
        if is_an_entry || described {
            in_copies.extend(found.profile);
        } else {
            profiles.extend(found.profile);
        }
    }
    let profile = profiles.pop().or_else(|| in_copies.pop());
    if profiles.is_empty() && in_copies.iter().all(|copy| profile.as_ref() == Some(copy)) {
        Ok(EntryColours {
            profile,
            tags_in_headers,
        })
    } else {
        Err(invalid("the file has more than one ICC profile".to_owned()))
    }
}

/// The header of the stream in the content of an `esds` box, or `None` where it holds none. The box has
/// descriptors inside each other (ISO/IEC 14496-1:2010, 7.2.6), and this follows them as FFmpeg does
/// (`ff_mov_read_esds` in `libavformat/mov_esds.c`).
fn header_in_descriptors(esds: &[u8]) -> Option<&[u8]> {
    const VERSION_AND_FLAGS: usize = 4;
    const STREAM: u8 = 3;
    const DECODER: u8 = 4;
    const HEADER: u8 = 5;
    /// What stands before the header: the type of the object and of the stream, a size and two bit rates.
    const BEFORE_THE_HEADER: usize = 13;

    let (tag, _, stream) = descriptor(esds.get(VERSION_AND_FLAGS..)?)?;
    // The number of the stream, and in its descriptor flags for the fields that follow.
    let mut before = 2;
    if tag == STREAM {
        let flags = *stream.get(before)?;
        before += 1;
        if flags & 0x80 != 0 {
            before += 2;
        }
        if flags & 0x40 != 0 {
            before += 1 + usize::from(*stream.get(before)?);
        }
        if flags & 0x20 != 0 {
            before += 2;
        }
    }
    let (tag, _, decoder) = descriptor(stream.get(before..)?)?;
    if tag != DECODER {
        return None;
    }
    let (tag, length, header) = descriptor(decoder.get(BEFORE_THE_HEADER..)?)?;
    (tag == HEADER).then(|| header.get(..length).unwrap_or(header))
}

/// The tag of the descriptor at the start of `bytes`, the length it states, and all that follows the two.
fn descriptor(bytes: &[u8]) -> Option<(u8, usize, &[u8])> {
    /// The length has seven bits in each byte. The highest bit says that another one follows.
    const MOST_BYTES_OF_A_LENGTH: usize = 4;
    const ANOTHER: u8 = 0x80;

    let (&tag, mut rest) = bytes.split_first()?;
    let mut length = 0;
    for _ in 0..MOST_BYTES_OF_A_LENGTH {
        let (&byte, after) = rest.split_first()?;
        rest = after;
        length = (length << 7) | usize::from(byte & !ANOTHER);
        if byte & ANOTHER == 0 {
            break;
        }
    }
    Some((tag, length, rest))
}

/// An error where [`content`] cuts the header of a stream at `bytes`. Its colours could stand in the rest.
fn not_cut(bytes: &Range<u64>) -> io::Result<()> {
    if bytes.end - bytes.start > MOST_BYTES {
        return Err(invalid(format!(
            "the header of the video stream in a sample entry is larger than {MOST_BYTES} bytes"
        )));
    }
    Ok(())
}

/// The first [`MOST_BYTES`] of `bytes`.
fn content<R: Read + Seek>(file: &mut R, bytes: &Range<u64>) -> io::Result<Vec<u8>> {
    let mut read = Vec::new();
    file.seek(SeekFrom::Start(bytes.start))?;
    file.by_ref()
        .take((bytes.end - bytes.start).min(MOST_BYTES))
        .read_to_end(&mut read)?;
    Ok(read)
}

/// What a visual sample entry holds before its boxes (ISO/IEC 14496-12:2015, 12.1.3.2).
const VISUAL_ENTRY: u64 = 78;

/// How many bytes the palette of the pictures takes, which a MOV file can hold before the boxes of a sample
/// entry, by the rule of FFmpeg (`ff_get_qtpalette` in `libavformat/qtpalette.c`).
fn palette_bytes<R: Read + Seek>(file: &mut R, entry: &BoxHeader) -> io::Result<u64> {
    /// Where the entry states the bits of a pixel and after them the number of its palette. The number 0
    /// means the one in the entry.
    const DEPTH: u64 = 74;
    const GREY: u8 = 0x20;
    /// The first colour takes four bytes, some flags two and the last colour two.
    const PALETTE_HEADER: u64 = 8;
    const COLOUR: u64 = 8;
    const LAST_COLOUR: u64 = 255;

    let [_, depth, number @ ..] = read_at::<_, 4>(file, entry, DEPTH)?;
    let grey_cinepak = entry.kind == *b"cvid" && depth & GREY != 0;
    if number != [0; 2] || grey_cinepak || ![1, 2, 4, 8].contains(&(depth & 0x1F)) {
        return Ok(0);
    }
    let first = u64::from(u32::from_be_bytes(read_at(file, entry, VISUAL_ENTRY)?));
    let last = u64::from(u16::from_be_bytes(read_at(file, entry, VISUAL_ENTRY + 6)?));
    let colours = if first <= LAST_COLOUR && last <= LAST_COLOUR {
        (last + 1).saturating_sub(first)
    } else {
        0
    };
    Ok(PALETTE_HEADER + COLOUR * colours)
}

/// The next box of a `wanted` type among the boxes of a sample entry. A MOV file can hold other bytes after
/// the boxes, such as four bytes of 0, so the search ends where no box fits. It is an error when such a type
/// stands in what is left, as FFmpeg cuts a box that is too long to the end of the entry and reads it.
fn next_property<R: Read + Seek>(
    file: &mut R,
    properties: &mut Range<u64>,
    length: u64,
    wanted: impl Fn([u8; 4]) -> bool,
) -> io::Result<Option<BoxHeader>> {
    loop {
        match BoxHeader::next(file, properties, length) {
            Ok(Some(header)) if !wanted(header.kind) => {}
            Err(error) if error.kind() == ErrorKind::InvalidData => {
                let rest = content(file, properties)?;
                let stands = |bytes: &[u8]| bytes.first_chunk().is_some_and(|&kind| wanted(kind));
                return if rest.windows(4).any(stands) {
                    Err(error)
                } else {
                    Ok(None)
                };
            }
            found => return found,
        }
    }
}

/// The box with the sizes of the samples in a sample table.
fn sample_sizes<R: Read + Seek>(
    file: &mut R,
    samples: &BoxHeader,
    length: u64,
) -> io::Result<BoxHeader> {
    match (
        only_box(file, samples, length, *b"stsz")?,
        only_box(file, samples, length, *b"stz2")?,
    ) {
        (Some(sizes), None) | (None, Some(sizes)) => Ok(sizes),
        (None, None) => Err(missing_in_track("stsz")),
        (Some(_), Some(_)) => Err(invalid(
            "an MP4 stbl box holds both an stsz and an stz2 box".to_owned(),
        )),
    }
}

/// How many entries an `stts` box holds (8.6.1.2). The box must be version 0 without flags. A box
/// whose length contradicts its count gives what is damaged.
fn time_entries<R: Read + Seek>(
    file: &mut R,
    table: &BoxHeader,
) -> io::Result<Result<u64, String>> {
    let [version, flags @ ..] = read_at::<_, 4>(file, table, 0)?;
    if version != 0 || flags != [0; 3] {
        return Err(invalid(format!(
            "an MP4 stts box has version {version} and flags {flags:?}, where 8.6.1.2 defines \
             version 0 with no flags"
        )));
    }
    let count = u64::from(u32::from_be_bytes(read_at(file, table, 4)?));
    let held = table.end - table.body - 8;
    if count.checked_mul(8) != Some(held) {
        return Ok(Err(format!(
            "the MP4 stts box at byte {} states {count} entries and holds {held} bytes for them",
            table.start
        )));
    }
    Ok(Ok(count))
}

/// How many samples an `stsz` or `stz2` box holds (8.7.3). The box must be version 0 without
/// flags and hold one size of each sample, or, in an `stsz` box, one size for all of them. A box
/// whose length contradicts its count gives what is damaged.
fn stored_samples<R: Read + Seek>(
    file: &mut R,
    sizes: &BoxHeader,
) -> io::Result<Result<u64, String>> {
    let kind = String::from_utf8_lossy(&sizes.kind).into_owned();
    let [version, flags @ ..] = read_at::<_, 4>(file, sizes, 0)?;
    if version != 0 || flags != [0; 3] {
        return Err(invalid(format!(
            "an MP4 {kind} box has version {version} and flags {flags:?}, where 8.7.3 defines \
             version 0 with no flags"
        )));
    }
    let count = u64::from(u32::from_be_bytes(read_at(file, sizes, 8)?));
    let field = read_at::<_, 4>(file, sizes, 4)?;
    let bits = if sizes.kind == *b"stz2" {
        let [.., bits] = field;
        if ![4, 8, 16].contains(&bits) {
            return Err(invalid(format!(
                "an MP4 stz2 box states sizes of {bits} bits, where 8.7.3.3 allows 4, 8 and 16"
            )));
        }
        u64::from(bits)
    } else if u32::from_be_bytes(field) == 0 {
        32
    } else {
        // One size for every sample, and no table.
        0
    };
    let needed = (count * bits).div_ceil(8);
    let held = sizes.end - sizes.body - 12;
    if held != needed {
        return Ok(Err(format!(
            "the MP4 {kind} box at byte {} states {count} samples and holds {held} bytes of \
             sizes, where they take {needed}",
            sizes.start
        )));
    }
    Ok(Ok(count))
}

/// The one box of `kind` in `parent`, or `None`; two of them are an error.
fn only_box<R: Read + Seek>(
    file: &mut R,
    parent: &BoxHeader,
    length: u64,
    kind: [u8; 4],
) -> io::Result<Option<BoxHeader>> {
    let mut boxes = parent.body();
    let first = find_box(file, &mut boxes, length, kind)?;
    if first.is_some() && find_box(file, &mut boxes, length, kind)?.is_some() {
        let kind = String::from_utf8_lossy(&kind).into_owned();
        return Err(invalid(format!("an MP4 box holds two {kind} boxes")));
    }
    Ok(first)
}

/// The `N` bytes at `offset` in the body of a box, which must hold them.
fn read_at<R: Read + Seek, const N: usize>(
    file: &mut R,
    header: &BoxHeader,
    offset: u64,
) -> io::Result<[u8; N]> {
    let start = header
        .body
        .checked_add(offset)
        .filter(|start| {
            start
                .checked_add(N as u64)
                .is_some_and(|end| end <= header.end)
        })
        .ok_or_else(|| {
            let kind = String::from_utf8_lossy(&header.kind).into_owned();
            invalid(format!(
                "the MP4 {kind} box ending at byte {} is cut short",
                header.end
            ))
        })?;
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn invalid(reason: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason)
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::*;

    fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap();
        [&size.to_be_bytes()[..], &kind, body].concat()
    }

    /// A version 0 header box that stores `value` after the version, the flags and two times.
    fn header(kind: [u8; 4], value: u32) -> Vec<u8> {
        boxed(
            kind,
            &[&[0; 12][..], &value.to_be_bytes(), &[0; 8]].concat(),
        )
    }

    fn track(id: u32, timescale: u32, lists: &[Vec<u8>]) -> Vec<u8> {
        let edits: Vec<u8> = lists
            .iter()
            .flat_map(|list| boxed(*b"edts", list))
            .collect();
        let media = boxed(*b"mdia", &header(*b"mdhd", timescale));
        boxed(*b"trak", &[header(*b"tkhd", id), edits, media].concat())
    }

    fn movie(tracks: &[Vec<u8>]) -> Vec<u8> {
        let body = [vec![header(*b"mvhd", 600)], tracks.to_vec()]
            .concat()
            .concat();
        [boxed(*b"ftyp", b"isom"), boxed(*b"moov", &body)].concat()
    }

    /// A track of a video with a sample entry for each of `entries`, which holds those boxes after what
    /// every visual entry holds.
    fn track_of_a_video(id: u32, entries: &[&[Vec<u8>]]) -> Vec<u8> {
        let entries: Vec<Vec<u8>> = entries
            .iter()
            .map(|properties| boxed(*b"av01", &[vec![0; 78], properties.concat()].concat()))
            .collect();
        track_with_entries(id, &entries)
    }

    /// An `esds` box with the `header` of a stream, whose descriptor of the stream has the `flags` and then the
    /// `fields` they announce. Each length takes four bytes, as FFmpeg writes it.
    fn esds(flags: u8, fields: &[u8], header: &[u8]) -> Vec<u8> {
        let described = |tag: u8, body: &[u8]| {
            let length = body.len();
            let sevens = [21, 14, 7, 0].map(|bits| u8::try_from((length >> bits) & 0x7F).unwrap());
            let [first, second, third, last] = sevens;
            let start = [tag, first | 0x80, second | 0x80, third | 0x80, last];
            [&start[..], body].concat()
        };
        let decoder = described(4, &[&[0; 13][..], &described(5, header)].concat());
        let stream = described(3, &[&[0, 1, flags][..], fields, &decoder].concat());
        boxed(*b"esds", &[&[0; 4][..], &stream].concat())
    }

    fn track_with_entries(id: u32, entries: &[Vec<u8>]) -> Vec<u8> {
        let count = u32::try_from(entries.len()).unwrap();
        let descriptions = boxed(
            *b"stsd",
            &[&[0; 4][..], &count.to_be_bytes(), &entries.concat()].concat(),
        );
        let samples = boxed(*b"minf", &boxed(*b"stbl", &descriptions));
        let media = boxed(*b"mdia", &[header(*b"mdhd", 1000), samples].concat());
        boxed(*b"trak", &[header(*b"tkhd", id), media].concat())
    }

    /// The profile of the track with the number `track_id`, whose entries have the type `av01`.
    fn profile_of_the_track(
        file: &[u8],
        track_id: u32,
        jpeg_2000: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        let codec = HeaderCodec {
            names_the_codec: &|kind| kind == *b"av01",
            jpeg_2000,
        };
        colours_of_the_track(&mut Cursor::new(file), file.len() as u64, track_id, codec)
            .map(|colours| colours.profile)
            .map_err(|error| error.to_string())
    }

    #[test]
    fn the_icc_profile_of_the_track_with_the_number_is_the_one_all_its_entries_have() {
        let colour = |kind: &[u8; 4], data: &[u8]| boxed(*b"colr", &[&kind[..], data].concat());
        let (one, other) = (colour(b"prof", b"one"), colour(b"rICC", b"other"));
        let nclx = colour(b"nclx", &[0; 7]);
        let number = colour(&[1, 0, 0, 0], &[0, 0, 16]);
        let in_the_header = colour(&[2, 0, 0, b'o'], b"ne");
        let jp2h = |boxes: &[Vec<u8>]| boxed(*b"jp2h", &boxes.concat());
        let header = jp2h(&[boxed(*b"ihdr", &[0; 14]), in_the_header.clone()]);
        let copied = boxed(*b"glbl", &header);
        let other_copied = boxed(*b"glbl", &jp2h(&[colour(&[2, 0, 0, b'o'], b"ther")]));
        let file = movie(&[
            track_of_a_video(1, &[slice::from_ref(&other)]),
            track_of_a_video(2, &[&[boxed(*b"av1C", &[0; 4]), nclx.clone(), one.clone()]]),
            track_of_a_video(3, &[&[nclx]]),
            track_of_a_video(4, &[slice::from_ref(&one), &[colour(b"rICC", b"one")]]),
            track_of_a_video(5, &[&[one.clone(), one.clone()]]),
            track_of_a_video(6, &[slice::from_ref(&one), slice::from_ref(&other)]),
            track_of_a_video(7, &[&[], slice::from_ref(&one)]),
            track_of_a_video(8, &[slice::from_ref(&one), &[]]),
            // In the header boxes of a Motion JPEG 2000 track.
            track_of_a_video(9, &[&[header.clone(), boxed(*b"fiel", &[1, 0])]]),
            track_of_a_video(10, &[slice::from_ref(&header), &[]]),
            track_of_a_video(11, &[&[], slice::from_ref(&header)]),
            track_of_a_video(12, &[&[header, one.clone()]]),
            track_of_a_video(13, &[&[jp2h(slice::from_ref(&number))]]),
            track_of_a_video(14, &[&[jp2h(&[number, in_the_header])]]),
            // As FFmpeg copies them.
            track_of_a_video(16, &[slice::from_ref(&copied), slice::from_ref(&copied)]),
            track_of_a_video(17, &[slice::from_ref(&copied), &[other_copied]]),
            track_of_a_video(18, &[&[copied, one]]),
        ]);
        let profile = |file: &[u8], track_id| profile_of_the_track(file, track_id, true);
        // Another codec has other content in the boxes of JPEG 2000.
        for (track, expected) in [(2, Some(b"one".to_vec())), (9, None), (17, None)] {
            assert_eq!(
                profile_of_the_track(&file, track, false),
                Ok(expected),
                "{track}"
            );
        }
        assert_eq!(profile(&file, 1), Ok(Some(b"other".to_vec())));
        for track in [2, 4, 9, 16] {
            assert_eq!(profile(&file, track), Ok(Some(b"one".to_vec())), "{track}");
        }
        for track in [3, 13, 15] {
            assert_eq!(profile(&file, track), Ok(None), "{track}");
        }
        assert_eq!(profile(b"", 1), Ok(None));
        let two = "the file has more than one ICC profile";
        for track in [5, 12, 18] {
            assert_eq!(profile(&file, track), Err(two.to_owned()), "{track}");
        }
        let twice =
            "a picture of the video holds an ICC profile and states its colours a second time";
        assert_eq!(profile(&file, 14), Err(twice.to_owned()));
        for track in [6, 7, 8, 10, 11, 17] {
            let differ = "the sample entries of the file do not all have the same ICC profile";
            assert_eq!(profile(&file, track), Err(differ.to_owned()), "{track}");
        }
    }

    #[test]
    fn the_icc_profile_in_a_copied_sample_entry_counts_like_that_of_the_track() {
        let (one, other) = (boxed(*b"colr", b"profone"), boxed(*b"colr", b"profother"));
        // The header of the stream is a whole sample entry. FFmpeg puts it into a `glbl` box, and that of some
        // codecs alone with four bytes of 0 after it.
        let copy_of = |properties: &[Vec<u8>]| {
            let entry = boxed(*b"av01", &[vec![0; 78], properties.concat()].concat());
            [boxed(*b"glbl", &entry), [entry, vec![0; 4]].concat()]
        };
        let [copy, alone] = copy_of(slice::from_ref(&one));
        let [other_copy, other_alone] = copy_of(slice::from_ref(&other));
        let jp2h = boxed(*b"jp2h", &boxed(*b"colr", b"\x02\x00\x00one"));
        let [copy_of_jpeg_2000, _] = copy_of(&[jp2h]);
        let nested = |count: usize| {
            (0..count).fold(one.clone(), |inside, _| {
                let [copy, _] = copy_of(slice::from_ref(&inside));
                copy
            })
        };
        let [long, long_alone] = copy_of(&[boxed(*b"free", &vec![0; 1 << 20]), one.clone()]);
        let two = "the file has more than one ICC profile";
        let differ = "the sample entries of the file do not all have the same ICC profile";
        let inside = "a sample entry of the file stands inside more than 8 others";
        let large = "the header of the video stream in a sample entry is larger than 1048576 bytes";
        let cases: [(&[&[Vec<u8>]], _); 13] = [
            (&[slice::from_ref(&copy)], Ok(())),
            (&[slice::from_ref(&alone)], Ok(())),
            (
                &[slice::from_ref(&copy), &[copy.clone(), one.clone()]],
                Ok(()),
            ),
            (&[&[nested(8)]], Ok(())),
            (&[&[nested(9)]], Err(inside)),
            (
                &[slice::from_ref(&copy), slice::from_ref(&other_copy)],
                Err(differ),
            ),
            (
                &[slice::from_ref(&alone), slice::from_ref(&other_alone)],
                Err(differ),
            ),
            (&[slice::from_ref(&copy), &[]], Err(differ)),
            (&[&[other_copy.clone(), one.clone()]], Err(two)),
            (&[&[copy.clone(), other_copy.clone()]], Err(two)),
            (&[&[one.clone(), other_alone.clone()]], Err(two)),
            (&[&[long]], Err(large)),
            (&[&[long_alone]], Err(large)),
        ];
        for (number, (entries, expected)) in cases.into_iter().enumerate() {
            let file = movie(&[track_of_a_video(1, entries)]);
            let expected = expected
                .map(|()| Some(b"one".to_vec()))
                .map_err(str::to_owned);
            assert_eq!(profile_of_the_track(&file, 1, false), expected, "{number}");
        }
        let file = movie(&[track_of_a_video(1, &[&[copy_of_jpeg_2000]])]);
        assert_eq!(
            profile_of_the_track(&file, 1, true),
            Ok(Some(b"one".to_vec()))
        );
        assert_eq!(profile_of_the_track(&file, 1, false), Ok(None));
    }

    #[test]
    fn the_icc_profile_in_the_esds_box_of_each_sample_entry_counts() {
        let jp2h = |profile: &[u8]| {
            let colour = boxed(*b"colr", &[&b"\x02\x00\x00"[..], profile].concat());
            boxed(*b"jp2h", &colour)
        };
        let (one, other) = (jp2h(b"one"), jp2h(b"other"));
        let plain = |header: &[u8]| esds(0, &[], header);
        let copy = boxed(
            *b"av01",
            &[&[0; 78][..], &boxed(*b"colr", b"profone")].concat(),
        );
        // A stream it depends on, an address of two bytes and a clock.
        let all_fields = esds(0xE0, &[0, 7, 2, b'a', b'b', 0, 8], &one);
        let short_lengths = [
            &b"\x00\x00\x00\x00\x03\x2a\x00\x01\x00\x04\x25"[..],
            &[0; 13],
            &[5, 22],
            &one,
        ]
        .concat();
        assert_eq!(one.len(), 22);
        // As FFmpeg writes it for JPEG 2000 today.
        let without_a_header = [
            &b"\x00\x00\x00\x00\x03\x15\x00\x01\x00\x04\x0d"[..],
            &[0; 13],
            &[6, 1, 2],
        ]
        .concat();
        let two = "the file has more than one ICC profile";
        let differ = "the sample entries of the file do not all have the same ICC profile";
        let found = || Ok(Some(b"one".to_vec()));
        let failed = |message: &str| Err(message.to_owned());
        let cases: [(&[&[Vec<u8>]], _); 11] = [
            (&[&[plain(&one)]], found()),
            (&[&[all_fields]], found()),
            (&[&[boxed(*b"esds", &short_lengths)]], found()),
            (&[&[plain(&copy)]], found()),
            (&[&[boxed(*b"esds", &without_a_header)]], Ok(None)),
            (&[&[plain(&[])]], Ok(None)),
            // The boxes of a MOV file beside those of MP4, and the one FFmpeg reads last.
            (&[&[one.clone(), plain(&one)]], found()),
            (&[&[one.clone(), plain(&other)]], failed(two)),
            (&[&[plain(&other), plain(&one)]], failed(two)),
            (&[&[plain(&one)], &[plain(&other)]], failed(differ)),
            (&[&[plain(&one)], &[]], failed(differ)),
        ];
        for (number, (entries, expected)) in cases.into_iter().enumerate() {
            let file = movie(&[track_of_a_video(1, entries)]);
            assert_eq!(profile_of_the_track(&file, 1, true), expected, "{number}");
        }
        // Another codec has other content in the header.
        let file = movie(&[track_of_a_video(1, &[&[plain(&one)]])]);
        assert_eq!(profile_of_the_track(&file, 1, false), Ok(None));
    }

    #[test]
    fn a_header_of_jpeg_2000_that_is_too_large_to_be_read_whole_is_an_error() {
        // The box `colr` around the profile takes 11 bytes.
        let jp2h = |size: usize| {
            let colour = [&b"\x02\x00\x00"[..], &vec![7; size - 11][..]].concat();
            boxed(*b"jp2h", &boxed(*b"colr", &colour))
        };
        let profile = |property: Vec<u8>| {
            let file = movie(&[track_of_a_video(1, &[&[property]])]);
            profile_of_the_track(&file, 1, true).map(|profile| profile.map(|bytes| bytes.len()))
        };
        let most = 1 << 20;
        let large = "the header of the video stream in a sample entry is larger than 1048576 bytes";
        assert_eq!(profile(jp2h(most)), Ok(Some(most - 11)));
        assert_eq!(profile(jp2h(most + 1)), Err(large.to_owned()));
        // The box around the header counts too.
        assert_eq!(
            profile(boxed(*b"glbl", &jp2h(most - 8))),
            Ok(Some(most - 19))
        );
        assert_eq!(
            profile(boxed(*b"glbl", &jp2h(most - 7))),
            Err(large.to_owned())
        );
        assert_eq!(profile(esds(0, &[], &jp2h(most))), Err(large.to_owned()));
    }

    #[test]
    fn the_icc_profile_in_a_stream_header_that_is_a_sample_entry_is_read() {
        let colour = |kind: &[u8; 4], data: &[u8]| boxed(*b"colr", &[&kind[..], data].concat());
        let entry =
            |properties: &[Vec<u8>]| boxed(*b"mjp2", &[vec![0; 78], properties.concat()].concat());
        let profile = |header: &[u8], jpeg_2000| {
            let codec = HeaderCodec {
                names_the_codec: &|kind| kind == *b"mjp2",
                jpeg_2000,
            };
            colours_in_header(header, codec)
                .map(|colours| colours.profile)
                .map_err(|error| error.to_string())
        };
        let one = colour(b"prof", b"one");
        let nclc = colour(b"nclc", &[0; 6]);
        let jp2h = boxed(*b"jp2h", &colour(&[2, 0, 0, b'o'], b"ne"));
        let found = Ok(Some(b"one".to_vec()));
        for properties in [
            &[one.clone()][..],
            &[nclc.clone(), one.clone()],
            // As FFmpeg's Matroska writer and as a MOV file can have them.
            &[vec![0; 4], one.clone()],
            &[one.clone(), vec![0; 4]],
        ] {
            assert_eq!(profile(&entry(properties), false), found);
        }
        for properties in [&[jp2h.clone()][..], &[nclc.clone(), jp2h.clone()]] {
            assert_eq!(profile(&entry(properties), true), found);
            assert_eq!(profile(&entry(properties), false), Ok(None));
        }
        for nothing in [&[][..], &[nclc], &[vec![0; 4]]] {
            assert_eq!(profile(&entry(nothing), true), Ok(None));
        }
        // The `jp2h` box alone is no entry.
        assert_eq!(profile(&jp2h, true), found);
        assert_eq!(profile(&jp2h, false), Ok(None));
        assert_eq!(
            profile(&entry(&[one.clone(), jp2h]), true),
            Err("the file has more than one ICC profile".to_owned())
        );
        // The colour box is cut.
        let whole = entry(slice::from_ref(&one));
        assert!(profile(&whole[..whole.len() - 1], false).is_err());
        // Zeros that end the boxes of a MOV file, with a colour box behind them.
        for (before, at) in [(boxed(*b"fiel", &[2, 1]), 96), (vec![0; 4], 90)] {
            let hidden = entry(&[before, vec![0; 4], one.clone()]);
            assert_eq!(
                profile(&hidden, false),
                Err(format!(
                    "the MP4 box at byte {at} of the stream header has the size 0, which only the last box of a \
                     file can have"
                ))
            );
        }
    }

    #[test]
    fn the_colour_tags_in_a_stream_header_that_is_a_sample_entry_are_read() {
        let entry = |properties: &[u8]| boxed(*b"av01", &[&[0; 78][..], properties].concat());
        let codec = HeaderCodec {
            names_the_codec: &|kind| kind == *b"av01",
            jpeg_2000: false,
        };
        let tags = |header: &[u8]| {
            colours_in_header(header, codec)
                .map(|colours| colours.tags_in_headers)
                .map_err(|error| error.kind())
        };
        let of_quicktime = boxed(*b"colr", b"nclc\x00\x0c\x01\x0d\x00\x00");
        let of_iso = boxed(*b"colr", b"nclx\x00\x01\x00\x02\x00\x01\x80");
        let profile = boxed(*b"colr", b"profone");
        assert_eq!(tags(&entry(&[])), Ok(vec![]));
        assert_eq!(tags(&entry(&profile)), Ok(vec![]));
        let both = entry(&[&of_quicktime[..], &profile, &of_iso].concat());
        assert_eq!(tags(&both), Ok(vec![[12, 0x10d], [1, 2]]));
        // In an entry inside another one.
        let copy = boxed(*b"glbl", &both);
        assert_eq!(tags(&entry(&copy)), Ok(vec![[12, 0x10d], [1, 2]]));
        // A header that is no entry.
        assert_eq!(tags(&boxed(*b"jp2h", &of_quicktime)), Ok(vec![]));
        let short = boxed(*b"colr", b"nclc\x00\x0c\x00");
        assert_eq!(tags(&entry(&short)), Err(ErrorKind::InvalidData));

        // In the second entry of a track. FFmpeg reads the tags of the track's own entries.
        let second = [boxed(*b"glbl", &entry(&of_iso)), of_quicktime];
        let file = movie(&[track_of_a_video(1, &[&[], &second])]);
        let colours = colours_of_the_track(&mut Cursor::new(&file), file.len() as u64, 1, codec);
        assert_eq!(colours.unwrap().tags_in_headers, [[1, 2]]);
    }

    #[test]
    fn colours_from_two_places_may_not_have_two_profiles() {
        let colours = |profile: Option<&[u8]>, tags: &[[u16; 2]]| EntryColours {
            profile: profile.map(<[u8]>::to_vec),
            tags_in_headers: tags.to_vec(),
        };
        let one: Option<&[u8]> = Some(b"one");
        for (first, second, expected) in [
            (None, None, None),
            (one, None, one),
            (None, one, one),
            (one, one, one),
        ] {
            let both = colours(first, &[[1, 13]]).with(colours(second, &[[12, 13]]));
            assert_eq!(both.unwrap(), colours(expected, &[[1, 13], [12, 13]]));
        }
        assert!(
            colours(one, &[])
                .with(colours(Some(b"other"), &[]))
                .is_err()
        );
    }

    #[test]
    fn a_stream_header_is_a_sample_entry_where_its_type_names_the_codec() {
        let codec = HeaderCodec {
            names_the_codec: &|kind| kind == *b"mjp2",
            jpeg_2000: true,
        };
        let is_entry = |header: &[u8]| codec.entry_in(header).is_some();
        // 86 bytes are the shortest entry.
        let shortest = boxed(*b"mjp2", &[0; 78]);
        assert!(is_entry(&shortest));
        for bytes in [0, 7, 8, 85] {
            assert!(!is_entry(&shortest[..bytes]), "{bytes}");
        }
        // The `jp2h` box alone, as FFmpeg copies it from the track of a MOV file.
        assert!(!is_entry(&boxed(*b"jp2h", &[0; 200])));
    }

    /// The profile of a video with one sample entry of the type `kind`, which states `depth` and the palette
    /// with the number `number`, and holds `rest` after that. Another track follows in the file.
    fn profile_after(
        kind: [u8; 4],
        depth: u8,
        number: u16,
        rest: &[&[u8]],
    ) -> io::Result<Option<Vec<u8>>> {
        let entry = [
            &[0; 75][..],
            &[depth],
            &number.to_be_bytes(),
            &rest.concat(),
        ]
        .concat();
        let file = movie(&[
            track_with_entries(1, &[boxed(kind, &entry)]),
            track_with_entries(2, &[]),
        ]);
        let codec = HeaderCodec {
            names_the_codec: &|_| false,
            jpeg_2000: false,
        };
        colours_of_the_track(&mut Cursor::new(&file), file.len() as u64, 1, codec)
            .map(|colours| colours.profile)
    }

    #[test]
    fn a_profile_after_the_palette_of_a_mov_file_is_read() {
        // The number of the first colour, flags and the number of the last colour, then eight bytes for
        // each colour.
        let palette = |first: u32, last: u16, colours: usize| {
            let head = [&first.to_be_bytes()[..], &[0x80, 0], &last.to_be_bytes()].concat();
            [head, vec![0x55; 8 * colours]].concat()
        };
        let colour = boxed(*b"colr", b"rICCone");
        let one = Some(b"one".to_vec());
        for (kind, depth, number, palette) in [
            (*b"raw ", 8, 0, palette(0, 255, 256)),
            (*b"raw ", 1, 0, palette(0, 1, 2)),
            (*b"raw ", 2, 0, palette(1, 3, 3)),
            (*b"raw ", 4, 0, palette(255, 255, 1)),
            // Numbers above 255 and a last colour before the first give no colours.
            (*b"raw ", 8, 0, palette(256, 255, 0)),
            (*b"raw ", 8, 0, palette(0, 256, 0)),
            (*b"raw ", 8, 0, palette(5, 3, 0)),
            // Shades of grey, which take no palette in Cinepak.
            (*b"raw ", 0x20 | 8, 0, palette(0, 1, 2)),
            (*b"cvid", 0x20 | 8, 0, Vec::new()),
            (*b"cvid", 8, 0, palette(0, 1, 2)),
            // A palette of the system, and a depth without one.
            (*b"raw ", 8, 0xFFFF, Vec::new()),
            (*b"raw ", 24, 0, Vec::new()),
        ] {
            let profile = profile_after(kind, depth, number, &[&palette, &colour]);
            let case = format!("{} {depth} {number} {}", kind.escape_ascii(), palette.len());
            assert_eq!(profile.expect(&case), one, "{case}");
        }
        let two = profile_after(*b"raw ", 8, 0, &[&palette(0, 1, 2), &colour, &colour]);
        assert_eq!(
            two.unwrap_err().to_string(),
            "the file has more than one ICC profile"
        );
    }

    #[test]
    fn bytes_that_hold_no_box_end_the_search_for_a_profile() {
        let colour = boxed(*b"colr", b"profone");
        for rest in [
            &[0; 4][..],
            &[0; 12],
            b"\0\0\0\x07pasp",
            b"\0\0\0\xFFpasp\0\0\0\x01",
        ] {
            let profile = profile_after(*b"raw ", 24, 0xFFFF, &[&colour, rest]);
            let case = rest.escape_ascii().to_string();
            assert_eq!(profile.expect(&case), Some(b"one".to_vec()), "{case}");
        }
    }

    #[test]
    fn a_colour_box_that_does_not_fit_is_an_error() {
        // The size of a box counts its header of 8 bytes, the type of the colours and the profile.
        let sized = |size: u32| [&size.to_be_bytes()[..], b"colrprofone"].concat();
        for (rest, reason) in [
            (
                sized(16),
                "colr box at byte 250 states a size of 16 bytes, and only 15 bytes fit",
            ),
            (
                sized(7),
                "colr box at byte 250 states a size of 7 bytes, and its header alone needs 8 bytes",
            ),
            // The size 0 means the rest of the file.
            (
                sized(0),
                "colr box at byte 250 states a size of 127 bytes, and only 15 bytes fit",
            ),
            (
                [&b"\0\0\0\xFFpasp"[..], &sized(15)].concat(),
                "pasp box at byte 250 states a size of 255 bytes, and only 23 bytes fit",
            ),
        ] {
            let error = profile_after(*b"raw ", 24, 0xFFFF, &[&rest]).expect_err(reason);
            assert_eq!(error.to_string(), format!("the MP4 {reason}"));
        }
        let profile = profile_after(*b"raw ", 24, 0xFFFF, &[&sized(15)]);
        assert_eq!(profile.expect("no error"), Some(b"one".to_vec()));
    }

    fn read(file: &[u8], track_id: u32) -> io::Result<Option<StoredEditList>> {
        edit_list(&mut Cursor::new(file), file.len() as u64, track_id, false)
    }

    #[test]
    fn the_edit_list_of_the_track_with_the_number_is_read_in_both_versions() {
        let version_0 = boxed(
            *b"elst",
            &[
                &[0, 0, 0, 0, 0, 0, 0, 1][..],
                &300u32.to_be_bytes(),
                &(-1i32).to_be_bytes(),
                &[0, 1, 0, 0],
            ]
            .concat(),
        );
        let version_1 = boxed(
            *b"elst",
            &[
                &[1, 0, 0, 1, 0, 0, 0, 1][..],
                &600u64.to_be_bytes(),
                &250i64.to_be_bytes(),
                &[0, 0, 0, 0],
            ]
            .concat(),
        );
        let file = movie(&[track(1, 1000, &[version_0]), track(2, 90_000, &[version_1])]);
        assert_eq!(
            read(&file, 1).unwrap(),
            Some(StoredEditList {
                movie_timescale: 600,
                media_timescale: 1000,
                repeats: false,
                edits: vec![StoredEdit {
                    duration: 300,
                    media_time: -1,
                    rate_integer: 1,
                    rate_fraction: 0
                }],
            })
        );
        assert_eq!(
            read(&file, 2).unwrap(),
            Some(StoredEditList {
                movie_timescale: 600,
                media_timescale: 90_000,
                repeats: true,
                edits: vec![StoredEdit {
                    duration: 600,
                    media_time: 250,
                    rate_integer: 0,
                    rate_fraction: 0
                }],
            })
        );
    }

    #[test]
    fn a_track_without_an_edit_list_has_none() {
        let empty = boxed(*b"elst", &[0; 8]);
        let file = movie(&[track(1, 1000, &[]), track(2, 1000, &[empty])]);
        assert_eq!(read(&file, 1).unwrap(), None);
        assert_eq!(read(&file, 2).unwrap(), None);
    }

    #[test]
    fn edit_lists_that_cannot_be_read_in_one_way_are_refused() {
        let short = boxed(*b"elst", &[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0]);
        let entry = boxed(
            *b"elst",
            &[&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 12]].concat(),
        );
        for file in [
            movie(&[track(1, 1000, &[short])]),
            movie(&[track(1, 1000, &[entry.clone(), entry.clone()])]),
            movie(&[
                track(1, 1000, std::slice::from_ref(&entry)),
                track(1, 1000, &[entry]),
            ]),
        ] {
            let error = read(&file, 1).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{error}");
        }
        let compressed = [
            boxed(*b"ftyp", b"qt  "),
            boxed(*b"moov", &boxed(*b"cmov", &[0; 8])),
        ]
        .concat();
        assert!(read(&compressed, 1).is_err_and(|error| error.to_string().contains("compressed")));
        // A track header of another version than 0 or 1.
        let mut unknown = movie(&[track(1, 1000, &[])]);
        let tkhd = unknown.windows(4).position(|kind| kind == b"tkhd").unwrap();
        unknown[tkhd + 4] = 2;
        assert!(read(&unknown, 1).is_err_and(|error| error.to_string().contains("version 2")));
    }

    #[test]
    fn a_track_outside_the_moov_box_is_an_error() {
        let track = track(1, 1000, &[]);
        for file in [
            [movie(&[]), track.clone()].concat(),
            boxed(*b"udta", &movie(&[track])),
        ] {
            assert!(read(&file, 1).is_err_and(|error| error.kind() == io::ErrorKind::InvalidData));
        }
    }

    #[test]
    fn only_a_stream_like_an_image_in_a_file_with_a_meta_box_needs_no_track() {
        let read =
            |file: &[u8], image| edit_list(&mut Cursor::new(file), file.len() as u64, 1, image);
        let meta = boxed(*b"meta", &[0; 4]);
        let still = [boxed(*b"ftyp", b"avif"), meta.clone()].concat();
        assert_eq!(read(&still, true).unwrap(), None);
        assert!(read(&still, false).is_err());
        assert!(read(&movie(&[]), true).is_err());
        // A video of one picture per second looks like an image, and its edit list counts.
        let list = boxed(
            *b"elst",
            &[&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 12]].concat(),
        );
        let listed = movie(&[track(1, 1, &[list])]);
        assert!(read(&[listed, meta].concat(), true).unwrap().is_some());
    }

    /// A fragment of the track `id` with one `trun` box of the version and flags `flags`, which
    /// states `count` samples and holds the fields `fields`.
    fn fragment(id: u32, flags: u32, count: u32, fields: &[u32]) -> Vec<u8> {
        let run: Vec<u8> = [&flags.to_be_bytes()[..], &count.to_be_bytes()]
            .concat()
            .into_iter()
            .chain(fields.iter().flat_map(|field| field.to_be_bytes()))
            .collect();
        let header = boxed(*b"tfhd", &[&[0; 4][..], &id.to_be_bytes()].concat());
        boxed(
            *b"moof",
            &boxed(*b"traf", &[header, boxed(*b"trun", &run)].concat()),
        )
    }

    fn negative(file: &[u8], track_id: u32) -> io::Result<bool> {
        negative_composition_offset(&mut Cursor::new(file), file.len() as u64, track_id)
    }

    #[test]
    fn a_negative_composition_offset_of_the_track_is_found_in_any_fragment() {
        // Duration and composition offset of each sample (0x900), version 1 and 0.
        let below = 0xffff_f000;
        let file = [
            movie(&[]),
            fragment(1, 0x0000_0900, 2, &[3600, 7200, 3600, 0]),
            fragment(2, 0x0100_0900, 1, &[3600, below]),
        ]
        .concat();
        assert!(!negative(&file, 1).unwrap());
        assert!(negative(&file, 2).unwrap());
        let late = [file.clone(), fragment(1, 0x0000_0800, 1, &[below])].concat();
        assert!(negative(&late, 1).unwrap());
        // Without composition offsets nothing is read from the samples.
        assert!(!negative(&fragment(1, 0x0000_0100, 1, &[below]), 1).unwrap());
        // A data offset and the flags of the first sample come before the samples.
        let with_both = fragment(1, 0x0000_0805, 1, &[8, 0, below]);
        assert!(negative(&with_both, 1).unwrap());
        let short = fragment(1, 0x0000_0900, 1, &[3600]);
        assert!(negative(&short, 1).is_err_and(|error| error.kind() == io::ErrorKind::InvalidData));
    }

    /// Four zero bytes, a text, an `mdat` box and a `moof` box that end after the file.
    const NO_BOXES: [&[u8]; 4] = [
        &[0; 4],
        b"written after the last box\n",
        b"\x00\x00\x01\x00mdat",
        b"\x00\x00\x01\x00moof",
    ];

    #[test]
    fn a_malformed_top_level_box_ends_the_search_for_fragments_without_a_trex_box() {
        let below = fragment(1, 0x0000_0800, 1, &[0xffff_f000]);
        let above = fragment(1, 0x0000_0800, 1, &[3600]);
        for bytes in NO_BOXES {
            let after = |file: &[u8]| [file, &above, bytes].concat();
            let plain = movie(&[]);
            assert!(!negative(&after(&plain), 1).unwrap(), "{bytes:?}");
            // FFmpeg reads no sample of a fragment behind them.
            assert!(
                !negative(&[&after(&plain)[..], &below].concat(), 1).unwrap(),
                "{bytes:?}"
            );
            // A fragment before the bytes still counts.
            assert!(
                negative(&after(&[plain, below.clone()].concat()), 1).unwrap(),
                "{bytes:?}"
            );
        }
        // Damage inside a fragment does not end the search.
        let short = fragment(1, 0x0000_0900, 1, &[3600]);
        assert!(negative(&[movie(&[]), short].concat(), 1).is_err());
    }

    #[test]
    fn a_fragment_behind_a_malformed_box_of_a_fragmented_file_counts() {
        let below = fragment(1, 0x0000_0800, 1, &[0xffff_f000]);
        let above = fragment(1, 0x0000_0800, 1, &[3600]);
        let extends = boxed(*b"trex", &[0; 24]);
        let start = [movie(&[boxed(*b"mvex", &extends)]), above.clone()].concat();
        let behind = |bytes: &[u8], rest: &[u8]| negative(&[&start, bytes, rest].concat(), 1);
        // FFmpeg reads the trex box in other places too.
        for start in [
            movie(&[boxed(*b"udta", &extends)]),
            [movie(&[]), extends.clone()].concat(),
            [&movie(&[])[..], b"\x10\x00\x00\x00udta", &extends].concat(),
            [&movie(&[])[..], b"\x00\x00\x00\x04mdat", &extends].concat(),
        ] {
            let file = [&start, NO_BOXES[1], &below].concat();
            assert!(negative(&file, 1).unwrap(), "{start:?}");
        }
        for bytes in [
            NO_BOXES[1],
            b"\x10\x00\x00\x00mdat",
            b"\x00\x00\x00\x04mdat",
        ] {
            assert!(!behind(bytes, &[]).unwrap(), "{bytes:?}");
            assert!(!behind(bytes, &above).unwrap(), "{bytes:?}");
            assert!(behind(bytes, &below).unwrap(), "{bytes:?}");
            // After a fragment without such an offset, and past the bytes read at once.
            let far = [&above[..], &vec![0; 1 << 16], &below].concat();
            assert!(behind(bytes, &far).unwrap(), "{bytes:?}");
        }
        // FFmpeg reads the `trun` boxes before the cut in a cut fragment.
        for cut in [&below[..below.len() - 1], NO_BOXES[3]] {
            assert!(
                behind(cut, &[]).is_err_and(|error| error.kind() == io::ErrorKind::InvalidData),
                "{cut:?}"
            );
        }
    }

    #[test]
    fn a_file_without_fragments_falls_short_only_of_the_size_of_its_mdat_box() {
        let stated = |parts: &[&[u8]]| {
            let file = parts.concat();
            statement(&mut Cursor::new(&file), file.len() as u64, 0).unwrap()
        };
        let movie = movie(&[]);
        let media = boxed(*b"mdat", &[1; 12]);
        let fragment = fragment(1, 0x0000_0800, 1, &[3600]);
        for bytes in &NO_BOXES[..2] {
            assert_eq!(stated(&[&movie, &media, bytes]), Statement::Unchecked);
            assert_eq!(stated(&[&media, &movie, bytes]), Statement::Unchecked);
            // With a fragment, the file is a fragmented one whatever the movie box says.
            assert!(matches!(
                stated(&[&movie, &fragment, &media, bytes]),
                Statement::Short(_)
            ));
        }
        assert_eq!(stated(&[&movie, &fragment, &media]), Statement::Unstated);
        assert!(matches!(
            stated(&[&movie, NO_BOXES[3]]),
            Statement::Short(_)
        ));
        assert_eq!(stated(&[&movie, &media]), Statement::Unchecked);
        // A size of zero runs to the end of the file.
        assert_eq!(
            stated(&[&movie, b"\x00\x00\x00\x00mdat", &[1; 5]]),
            Statement::Unchecked
        );
        let at = movie.len();
        for (cut, reason) in [
            (
                &media[..19],
                format!(
                    "the MP4 mdat box at byte {at} states a size of 20 bytes, and only 19 bytes fit"
                ),
            ),
            // The size in 64 bits is cut.
            (
                b"\x00\x00\x00\x01mdat\x00\x00\x00\x00".as_slice(),
                format!("the MP4 box header at byte {at} is cut short"),
            ),
        ] {
            assert_eq!(stated(&[&movie, cut]), Statement::Short(reason));
        }
    }

    /// A movie with one video track whose sample table holds `tables`.
    fn sampled(timescale: u32, tables: &[Vec<u8>]) -> Vec<u8> {
        movie(&[sampled_track(timescale, tables)])
    }

    /// A fragmented movie, whose moov box holds `tables` and an mvex box.
    fn fragmented(timescale: u32, tables: &[Vec<u8>]) -> Vec<u8> {
        movie(&[sampled_track(timescale, tables), boxed(*b"mvex", &[])])
    }

    fn sampled_track(timescale: u32, tables: &[Vec<u8>]) -> Vec<u8> {
        let table = boxed(*b"stbl", &tables.concat());
        let media = boxed(
            *b"mdia",
            &[header(*b"mdhd", timescale), boxed(*b"minf", &table)].concat(),
        );
        boxed(*b"trak", &[header(*b"tkhd", 1), media].concat())
    }

    fn times(entries: &[(u32, u32)]) -> Vec<u8> {
        let count = u32::try_from(entries.len()).unwrap();
        let body: Vec<u8> = entries
            .iter()
            .flat_map(|(samples, delta)| [samples.to_be_bytes(), delta.to_be_bytes()].concat())
            .collect();
        boxed(
            *b"stts",
            &[&[0; 4][..], &count.to_be_bytes(), &body].concat(),
        )
    }

    /// An `stsz` box of `count` samples of one size.
    fn sizes(count: u32) -> Vec<u8> {
        boxed(
            *b"stsz",
            &[&[0, 0, 0, 0, 0, 0, 4, 0][..], &count.to_be_bytes()].concat(),
        )
    }

    /// An `stz2` box of `count` sizes of `bits` bits each, `held` bytes of them.
    fn compact(bits: u8, count: u32, held: usize) -> Vec<u8> {
        let fields = [0, 0, 0, 0, 0, 0, 0, bits];
        boxed(
            *b"stz2",
            &[&fields[..], &count.to_be_bytes(), &vec![1; held]].concat(),
        )
    }

    /// An `stsz` box that gives each of `count` samples a size, with `held` bytes of them.
    fn listed(count: u32, held: usize) -> Vec<u8> {
        boxed(
            *b"stsz",
            &[&[0; 8][..], &count.to_be_bytes(), &vec![0; held]].concat(),
        )
    }

    #[test]
    fn a_track_with_two_sample_descriptions_is_told_from_one_with_one() {
        let descriptions = |count: u32| {
            boxed(
                *b"stsd",
                &[
                    &[0; 4][..],
                    &count.to_be_bytes(),
                    &boxed(*b"mjp2", &[0; 78]),
                ]
                .concat(),
            )
        };
        let one = |file: &[u8], track| {
            has_one_sample_description(&mut Cursor::new(file), file.len() as u64, track)
        };
        for (count, expected) in [(0, false), (1, true), (2, false)] {
            let file = sampled(24, &[descriptions(count)]);
            assert_eq!(one(&file, 1).unwrap(), expected, "{count}");
            assert!(!one(&file, 2).unwrap(), "another track");
        }
        assert!(one(&sampled(24, &[]), 1).is_err());
        assert!(!one(&[], 1).unwrap());
    }

    fn durations(file: &[u8]) -> io::Result<SampleDurations> {
        sample_durations(&mut Cursor::new(file), file.len() as u64, 1)
    }

    #[test]
    fn the_sample_table_states_one_duration_only_for_every_sample_it_holds() {
        let equal = SampleDurations::Equal {
            delta: 512,
            timescale: 12_800,
            samples: 25,
        };
        let file = sampled(12_800, &[times(&[(20, 512), (0, 9), (5, 512)]), sizes(25)]);
        assert_eq!(durations(&file).unwrap(), equal);
        for table in [
            listed(25, 100),
            compact(4, 25, 13),
            compact(8, 25, 25),
            compact(16, 25, 50),
        ] {
            assert_eq!(
                durations(&sampled(12_800, &[times(&[(25, 512)]), table])).unwrap(),
                equal
            );
        }
        assert_eq!(
            durations(&sampled(
                12_800,
                &[times(&[(12, 512), (13, 1024)]), sizes(25)]
            ))
            .unwrap(),
            SampleDurations::Several {
                one: 512,
                other: 1024
            }
        );
        for (entries, timed) in [
            (vec![(24, 512)], 24),
            (vec![(26, 512)], 26),
            (vec![(12, 512), (12, 1024)], 24),
        ] {
            let miscounted =
                format!("the sample table of the video track times {timed} pictures and holds 25");
            for file in [
                sampled(12_800, &[times(&entries), sizes(25)]),
                fragmented(12_800, &[times(&entries), sizes(25)]),
            ] {
                assert_eq!(
                    durations(&file).unwrap(),
                    SampleDurations::Damaged(miscounted.clone())
                );
            }
        }
        for file in [
            sampled(12_800, &[times(&[]), sizes(0)]),
            fragmented(12_800, &[times(&[]), sizes(0)]),
            fragmented(12_800, &[times(&[(25, 512)]), sizes(25)]),
        ] {
            assert_eq!(durations(&file).unwrap(), SampleDurations::Unstated);
        }
    }

    /// The stts box starts after ftyp and the headers of moov, mvhd, trak, tkhd, mdia, mdhd, minf
    /// and stbl; the size box after an stts box of one entry.
    #[test]
    fn a_sample_table_box_whose_length_contradicts_its_count_is_damaged() {
        let one = times(&[(25, 512)]);
        let mut cut = one.clone();
        cut[15] = 2;
        let one_size_and_a_list = boxed(
            *b"stsz",
            &[&[0, 0, 0, 0, 0, 0, 4, 0][..], &25u32.to_be_bytes(), &[0; 4]].concat(),
        );
        for (tables, found) in [
            (
                vec![cut, sizes(25)],
                "the MP4 stts box at byte 148 states 2 entries and holds 8 bytes for them",
            ),
            (
                vec![one.clone(), compact(8, 25, 24)],
                "the MP4 stz2 box at byte 172 states 25 samples and holds 24 bytes of sizes, \
                 where they take 25",
            ),
            (
                vec![one.clone(), listed(25, 96)],
                "the MP4 stsz box at byte 172 states 25 samples and holds 96 bytes of sizes, \
                 where they take 100",
            ),
            (
                vec![one, one_size_and_a_list],
                "the MP4 stsz box at byte 172 states 25 samples and holds 4 bytes of sizes, \
                 where they take 0",
            ),
        ] {
            for file in [sampled(12_800, &tables), fragmented(12_800, &tables)] {
                assert_eq!(
                    durations(&file).unwrap(),
                    SampleDurations::Damaged(found.to_owned())
                );
            }
        }
    }

    #[test]
    fn a_sample_table_seizurecheck_cannot_read_alike_to_ffmpeg_is_an_error() {
        let one = times(&[(25, 512)]);
        let mut version_1 = one.clone();
        version_1[8] = 1;
        let mut flagged = one.clone();
        flagged[11] = 1;
        let mut flagged_sizes = sizes(25);
        flagged_sizes[11] = 1;
        for (tables, found) in [
            (
                vec![version_1, sizes(25)],
                "an MP4 stts box has version 1 and flags [0, 0, 0]",
            ),
            (
                vec![flagged, sizes(25)],
                "an MP4 stts box has version 0 and flags [0, 0, 1]",
            ),
            (
                vec![one.clone(), one.clone(), sizes(25)],
                "an MP4 box holds two stts boxes",
            ),
            (
                vec![one.clone(), sizes(25), sizes(25)],
                "an MP4 box holds two stsz boxes",
            ),
            (
                vec![one.clone(), compact(8, 25, 25), compact(8, 25, 25)],
                "an MP4 box holds two stz2 boxes",
            ),
            (
                vec![one.clone(), sizes(25), compact(8, 25, 25)],
                "an MP4 stbl box holds both an stsz and an stz2 box",
            ),
            (vec![one.clone()], "an MP4 trak box has no stsz box"),
            (
                vec![one.clone(), flagged_sizes],
                "an MP4 stsz box has version 0 and flags [0, 0, 1]",
            ),
            (
                vec![one.clone(), compact(7, 25, 22)],
                "an MP4 stz2 box states sizes of 7 bits",
            ),
        ] {
            let error = durations(&sampled(12_800, &tables)).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{error}");
            assert!(error.to_string().starts_with(found), "{error}");
        }
    }
}
