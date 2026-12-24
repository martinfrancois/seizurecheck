//! What seizurecheck reads from the boxes of an MP4 file itself.
//!
//! The length of a fragmented MP4. Check the box sizes separately from the duration, which
//! FFmpeg can derive from the fragments it sees. The movie-wide duration in `mehd` does not
//! establish the length of the selected video track.
//! Why: `docs/adr/0236-fragmented-mp4-box-sizes-show-cuts.md`.
//!
//! The edit list of the video track, which seizurecheck applies to the frames itself. Why:
//! `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
//!
//! The ICC profiles of an MP4, MOV or AVIF file, of which FFmpeg hands on one kind and the last. Why:
//! `docs/adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md`,
//! `docs/adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md` and, for the `jp2h` box,
//! `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::ops::Range;

use crate::icc::MOST_BYTES;
use crate::jpeg2000;
use crate::stated_length::Statement;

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
            return Ok(Statement::Unchecked);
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
/// then applies none either. `None` too when the file has no `moov` box or no such track: the
/// stream is then an image item of a HEIF or AVIF file, which FFmpeg numbers by its item.
pub(crate) fn edit_list<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
) -> io::Result<Option<StoredEditList>> {
    let mut top = 0..length;
    let Some(movie) = find_box(file, &mut top, length, *b"moov")? else {
        return Ok(None);
    };
    let mut movie_timescale = None;
    let mut found = None;
    let mut boxes = movie.body();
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
        return Ok(None);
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
    let mut top = 0..length;
    while let Some(fragment) = find_box(file, &mut top, length, *b"moof")? {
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
    }
    Ok(false)
}

/// Whether a `trun` box gives a sample a negative composition offset.
fn run_has_negative_offset<R: Read + Seek>(file: &mut R, run: &BoxHeader) -> io::Result<bool> {
    let [_, _, flags_middle, flags_low] = read_at(file, run, 0)?;
    // The composition offset of each sample is present (0x800).
    if flags_middle & 0x08 == 0 {
        return Ok(false);
    }
    let count = u64::from(u32::from_be_bytes(read_at(file, run, 4)?));
    // A data offset (0x1) and the flags of the first sample (0x4) may follow the count.
    let first_sample = 8 + 4 * u64::from(flags_low & 0x01) + 4 * u64::from((flags_low >> 2) & 0x01);
    // Each sample stores its duration (0x100), size (0x200), flags (0x400) and composition
    // offset in this order, each in 4 bytes, where present.
    let fields = u64::from((flags_middle & 0x0f).count_ones());
    let offset_at = 4 * u64::from((flags_middle & 0x07).count_ones());
    let held = run.end - run.body;
    if count
        .checked_mul(4 * fields)
        .and_then(|samples| samples.checked_add(first_sample))
        .is_none_or(|needed| needed > held)
    {
        return Err(invalid(format!(
            "an MP4 trun box states {count} samples and holds {held} bytes"
        )));
    }
    file.seek(SeekFrom::Start(run.body + first_sample))?;
    let mut sample = vec![0; usize::try_from(4 * fields).unwrap_or(16)];
    for _ in 0..count {
        file.read_exact(&mut sample)?;
        let at = usize::try_from(offset_at).unwrap_or(0);
        let offset =
            i32::from_be_bytes([sample[at], sample[at + 1], sample[at + 2], sample[at + 3]]);
        if offset < 0 {
            return Ok(true);
        }
    }
    Ok(false)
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
        let sizes = match (
            only_box(file, &samples, length, *b"stsz")?,
            only_box(file, &samples, length, *b"stz2")?,
        ) {
            (Some(sizes), None) | (None, Some(sizes)) => sizes,
            (None, None) => return Err(missing_in_track("stsz")),
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "an MP4 stbl box holds both an stsz and an stz2 box".to_owned(),
                ));
            }
        };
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

/// The ICC profile of the track whose `tkhd` box holds `track_id`: the `colr` box of the type `prof` or
/// `rICC` in its sample entry (ISO/IEC 14496-12:2015, 12.1.5), or, with `jpeg_2000`, the profile in the `jp2h`
/// box, which FFmpeg copies to a `glbl` box. Two profiles in one entry, and entries that differ, are an error,
/// as nothing says which colours all pictures have.
pub(crate) fn colour_profile<R: Read + Seek>(
    file: &mut R,
    length: u64,
    track_id: u32,
    jpeg_2000: bool,
) -> io::Result<Option<Vec<u8>>> {
    const JPEG_2000_HEADERS: [[u8; 4]; 2] = [*b"jp2h", *b"glbl"];
    /// The version and flags of an `stsd` box, and how many entries it holds.
    const DESCRIPTION_HEADER: u64 = 8;

    let mut of_the_track: Option<Option<Vec<u8>>> = None;
    let mut top = 0..length;
    let Some(movie) = find_box(file, &mut top, length, *b"moov")? else {
        return Ok(None);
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
            let mut profiles = Vec::new();
            let properties = entry.after(VISUAL_ENTRY + palette_bytes(file, &entry)?);
            let mut colours = properties.clone();
            while let Some(colour) = next_property(file, &mut colours, length, *b"colr")? {
                if matches!(&read_at::<_, 4>(file, &colour, 0)?, b"prof" | b"rICC") {
                    let mut profile = Vec::new();
                    let bytes = (colour.end - colour.body - 4).min(MOST_BYTES);
                    file.by_ref().take(bytes).read_to_end(&mut profile)?;
                    profiles.push(profile);
                }
            }
            for kind in JPEG_2000_HEADERS.into_iter().filter(|_| jpeg_2000) {
                let mut headers = properties.clone();
                while let Some(header) = next_property(file, &mut headers, length, kind)? {
                    let mut boxes = Vec::new();
                    file.seek(SeekFrom::Start(header.body))?;
                    let bytes = (header.end - header.body).min(MOST_BYTES);
                    file.by_ref().take(bytes).read_to_end(&mut boxes)?;
                    let profile = jpeg2000::icc_profile(&boxes)
                        .map_err(|unsettled| invalid(unsettled.to_string()))?;
                    profiles.extend(profile.map(<[u8]>::to_vec));
                }
            }
            let of_the_entry = profiles.pop();
            if !profiles.is_empty() {
                return Err(invalid("the file has more than one ICC profile".to_owned()));
            }
            if *of_the_track.get_or_insert_with(|| of_the_entry.clone()) != of_the_entry {
                return Err(invalid(
                    "the sample entries of the file do not all have the same ICC profile"
                        .to_owned(),
                ));
            }
        }
    }
    Ok(of_the_track.flatten())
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

/// The next box of the type `wanted` among the boxes of a sample entry. A MOV file can hold other bytes after
/// the boxes, such as four bytes of 0, so the search ends where no box fits. It is an error when the type
/// stands in what is left, as FFmpeg cuts a box that is too long to the end of the entry and reads it.
fn next_property<R: Read + Seek>(
    file: &mut R,
    properties: &mut Range<u64>,
    length: u64,
    wanted: [u8; 4],
) -> io::Result<Option<BoxHeader>> {
    match find_box(file, properties, length, wanted) {
        Err(error) if error.kind() == ErrorKind::InvalidData => {
            let mut rest = Vec::new();
            file.seek(SeekFrom::Start(properties.start))?;
            file.by_ref()
                .take((properties.end - properties.start).min(MOST_BYTES))
                .read_to_end(&mut rest)?;
            if rest.windows(4).any(|kind| kind == wanted) {
                return Err(error);
            }
            Ok(None)
        }
        found => found,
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
    use std::io::Cursor;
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
        let profile_of = |file: &[u8], track_id, jpeg_2000| {
            colour_profile(
                &mut Cursor::new(file),
                file.len() as u64,
                track_id,
                jpeg_2000,
            )
            .map_err(|error| error.to_string())
        };
        let profile = |file: &[u8], track_id| profile_of(file, track_id, true);
        // Another codec has other content in these boxes.
        for (track, expected) in [(2, Some(b"one".to_vec())), (9, None), (17, None)] {
            assert_eq!(profile_of(&file, track, false), Ok(expected), "{track}");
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
        colour_profile(&mut Cursor::new(&file), file.len() as u64, 1, false)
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
        edit_list(&mut Cursor::new(file), file.len() as u64, track_id)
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
    fn a_stream_without_a_track_has_no_edit_list() {
        // A still HEIF or AVIF image stores its picture as an item, without a moov box.
        let still = [boxed(*b"ftyp", b"avif"), boxed(*b"meta", &[0; 4])].concat();
        assert_eq!(read(&still, 1).unwrap(), None);
        assert_eq!(read(&movie(&[track(2, 1000, &[])]), 1).unwrap(), None);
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
