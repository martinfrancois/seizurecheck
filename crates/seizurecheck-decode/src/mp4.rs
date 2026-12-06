//! What seizurecheck reads from the boxes of an MP4 file itself.
//!
//! The length of a fragmented MP4. Check the box sizes separately from the duration, which
//! FFmpeg can derive from the fragments it sees. The movie-wide duration in `mehd` does not
//! establish the length of the selected video track.
//! Why: `docs/adr/0236-fragmented-mp4-box-sizes-show-cuts.md`.
//!
//! The edit list of the video track, which seizurecheck applies to the frames itself. Why:
//! `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::ops::Range;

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
    body: u64,
    end: u64,
}

impl BoxHeader {
    fn body(&self) -> Range<u64> {
        self.body..self.end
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
}
