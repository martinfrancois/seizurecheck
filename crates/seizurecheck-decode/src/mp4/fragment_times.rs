//! The times of the pictures of a fragmented MP4 file that FFmpeg does not move by one amount.
//!
//! FFmpeg moves the time of each sample later by the largest negative composition offset of the
//! track that it has read when it returns the sample (`mov_read_trun` and `mov_finalize_packet` in
//! `libavformat/mov.c`). That amount differs within a video in two cases:
//!
//! * With an index of the fragments (`sidx`) up to the end of the file, FFmpeg reads a fragment only
//!   when it gets there, and a later fragment can have a larger negative offset.
//! * FFmpeg starts the decoding times of the samples in the `moov` box that much earlier, which
//!   undoes the move for them (`mov_build_index`), and not those of the fragments after them.
//!
//! The boxes give each sample its composition time, and with it the amount FFmpeg moved it by. Why:
//! `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.

// The times of the frames decide the verdicts.
#![deny(clippy::float_arithmetic)]

use std::io::{self, ErrorKind, Read, Seek};

use super::{
    BoxHeader, RunHeader, find_box, invalid, missing_in_track, read_at, sample_sizes, sample_table,
    stored_samples, visit_fragments,
};
use crate::file_bytes::{bytes_at, position_of};

/// The composition times of the samples of a track, by where the file holds each sample.
#[derive(Debug)]
pub(crate) struct FragmentTimes {
    /// The least FFmpeg moves a sample by: the largest negative offset up to the first fragment
    /// with samples of the track, or 0 where a sample table holds the first samples.
    first_shift: i64,
    /// The most FFmpeg moves a sample by: the largest negative offset of the track.
    largest_shift: i64,
    /// The samples of the sample table, in the order of the file.
    listed: Vec<ListedSample>,
    /// The runs of samples in the fragments, in the order of the file.
    runs: Vec<Run>,
    /// The run of the sample looked up last.
    open: Option<OpenRun>,
}

/// A sample of the sample table.
#[derive(Clone, Copy, Debug)]
struct ListedSample {
    start: u64,
    /// Its composition time.
    time: i64,
}

/// The samples of one `trun` box, which lie one after the other in the file.
#[derive(Debug)]
struct Run {
    /// Where the first sample starts.
    start: u64,
    /// Where the last sample ends.
    end: u64,
    /// The decoding time of the first sample.
    decoding_time: i64,
    header: RunHeader,
    defaults: Defaults,
}

/// What a sample has where its `trun` box does not say.
#[derive(Clone, Copy, Debug)]
struct Defaults {
    duration: u32,
    size: u32,
}

/// The fields of one sample of a run.
struct Sample {
    duration: u32,
    size: u32,
    composition_offset: i32,
}

/// How far the samples of a run have been looked up. The samples come in the order of the run, so
/// each lookup goes on from the one before.
#[derive(Debug)]
struct OpenRun {
    run: usize,
    /// The fields of all samples, as the box holds them.
    fields: Vec<u8>,
    /// The number of the next sample, where it starts and its decoding time.
    next: u64,
    start: u64,
    decoding_time: i64,
}

impl Run {
    /// The `index`th sample. `fields` holds the fields of all samples.
    fn sample(&self, fields: &[u8], index: u64) -> Sample {
        let length = self.header.sample_bytes();
        let own = usize::try_from(index * length)
            .ok()
            .and_then(|at| fields.get(at..)?.get(..usize::try_from(length).ok()?))
            .unwrap_or_default();
        let mut stored = own
            .as_chunks()
            .0
            .iter()
            .map(|field| u32::from_be_bytes(*field));
        let mut field = |present: bool, default| {
            if present {
                stored.next().unwrap_or(default)
            } else {
                default
            }
        };
        let has = |field| self.header.present & field != 0;
        let duration = field(has(RunHeader::DURATIONS), self.defaults.duration);
        let size = field(has(RunHeader::SIZES), self.defaults.size);
        field(has(RunHeader::FLAGS), 0);
        Sample {
            duration,
            size,
            composition_offset: field(has(RunHeader::OFFSETS), 0).cast_signed(),
        }
    }

    /// The fields of all samples, as the box holds them.
    fn fields<R: Read + Seek>(&self, file: &mut R) -> io::Result<Vec<u8>> {
        let samples = &self.header.samples;
        let length = samples.end - samples.start;
        let fields = bytes_at(
            file,
            samples.start,
            usize::try_from(length).map_err(|_| too_large())?,
        )?;
        if fields.len() as u64 == length {
            Ok(fields)
        } else {
            Err(ErrorKind::UnexpectedEof.into())
        }
    }

    /// Sets where the run ends, and gives the decoding time after its last sample, or what is wrong
    /// with the run. Also gives its largest negative composition offset, 0 where it has none.
    fn measure<R: Read + Seek>(&mut self, file: &mut R) -> io::Result<(io::Result<i64>, i64)> {
        let count = self.header.count;
        let (bytes, ticks, shift) = if self.header.sample_bytes() == 0 {
            // Every sample is like the others, and the count can be any number.
            (
                count.checked_mul(u64::from(self.defaults.size)),
                count.checked_mul(u64::from(self.defaults.duration)),
                0,
            )
        } else {
            let fields = self.fields(file)?;
            let mut bytes = Some(0_u64);
            let mut ticks = Some(0_u64);
            let mut shift = 0;
            for index in 0..count {
                let sample = self.sample(&fields, index);
                bytes = bytes.and_then(|sum| sum.checked_add(u64::from(sample.size)));
                ticks = ticks.and_then(|sum| sum.checked_add(u64::from(sample.duration)));
                shift = shift.max(-i64::from(sample.composition_offset));
            }
            (bytes, ticks, shift)
        };
        let end = bytes.and_then(|bytes| self.start.checked_add(bytes));
        let after = ticks.and_then(|ticks| self.decoding_time.checked_add_unsigned(ticks));
        self.end = end.unwrap_or(self.start);
        Ok((end.and(after).ok_or_else(too_large), shift))
    }
}

fn too_large() -> io::Error {
    invalid("an MP4 trun box states times or sizes too large to read".to_owned())
}

impl FragmentTimes {
    /// The times of the samples of the track `track_id`, or `None` where FFmpeg moves all of them
    /// by the same amount. What the times need and the amounts do not is an error only where these
    /// differ. `listed` gives where the first samples of FFmpeg's index start, as many
    /// as asked for, with their decoding times.
    pub(crate) fn read<R: Read + Seek>(
        file: &mut R,
        length: u64,
        track_id: u32,
        listed: impl Fn(usize) -> Vec<(u64, i64)>,
    ) -> io::Result<Option<Self>> {
        let Some(movie) = find_box(file, &mut (0..length), length, *b"moov")? else {
            return Ok(None);
        };
        if find_box(file, &mut movie.body(), length, *b"mvex")?.is_none() {
            return Ok(None);
        }
        let late = reads_fragments_late(file, length)?;
        // FFmpeg's index starts this much before 0 with a sample table that has negative offsets.
        let early = listed(1)
            .first()
            .map_or(0, |(_, time)| time.saturating_neg().max(0));
        if !late && early == 0 {
            return Ok(None);
        }
        let mut fragments = Fragments {
            track_id,
            defaults: defaults(file, &movie, length)?,
            runs: Vec::new(),
            decoding_time: None,
            first_shift: Some(0),
            largest_shift: early,
            fault: None,
        };
        let table = match table_of(file, &movie, length, track_id) {
            Err(error) if error.kind() == ErrorKind::InvalidData => {
                fragments.fault = Some(error);
                None
            }
            table => table?,
        };
        if table.is_none() && fragments.fault.is_none() {
            if !late {
                return Ok(None);
            }
            // The first fragment holds the first pictures. Behind a table, FFmpeg goes on from the
            // time where that ends, which is not read here.
            fragments.decoding_time = Some(0);
            fragments.first_shift = None;
            fragments.largest_shift = 0;
        }
        visit_fragments(file, length, &mut |file, fragment| {
            fragments.take(file, fragment, length)?;
            Ok(false)
        })?;
        let Fragments {
            mut runs,
            first_shift,
            largest_shift,
            fault,
            ..
        } = fragments;
        let first_shift = first_shift.unwrap_or(0);
        if largest_shift <= first_shift || runs.is_empty() {
            return Ok(None);
        }
        if let Some(fault) = fault {
            return Err(fault);
        }
        let listed = match table {
            Some((samples, count)) => {
                let listed = usize::try_from(count).map_or_default(listed);
                if listed.len() as u64 != count {
                    return Err(invalid(format!(
                        "FFmpeg lists {} of the {count} pictures in the sample table of the video \
                         track",
                        listed.len()
                    )));
                }
                with_offsets(file, &samples, length, &listed, early)?
            }
            None => Vec::new(),
        };
        runs.retain(|run| run.start < run.end);
        runs.sort_by_key(|run| run.start);
        if runs.windows(2).any(|pair| pair[1].start < pair[0].end) {
            return Err(invalid(
                "two MP4 trun boxes of the video track place pictures at the same bytes".to_owned(),
            ));
        }
        Ok(Some(Self {
            first_shift,
            largest_shift,
            listed,
            runs,
            open: None,
        }))
    }

    /// The time of the sample that starts at the byte `start`, which FFmpeg gives the time `pts`,
    /// moved by no more than the least that FFmpeg moves a sample of the track by. `None` where the
    /// boxes place no such sample there, or one that FFmpeg cannot have moved to `pts`.
    pub(crate) fn corrected<R: Read + Seek>(
        &mut self,
        file: &mut R,
        start: u64,
        pts: i64,
    ) -> io::Result<Option<i64>> {
        let ((Some(time), None) | (None, Some(time))) =
            (self.listed_time(start), self.time_in_a_run(file, start)?)
        else {
            return Ok(None);
        };
        let shift = pts
            .checked_sub(time)
            .filter(|shift| (self.first_shift..=self.largest_shift).contains(shift));
        Ok(shift.map(|shift| pts - (shift - self.first_shift)))
    }

    /// The composition time of the one sample of the sample table that starts at `start`.
    fn listed_time(&self, start: u64) -> Option<i64> {
        let from = self.listed.partition_point(|sample| sample.start < start);
        let mut here = self.listed[from..]
            .iter()
            .take_while(|sample| sample.start == start);
        let sample = here.next()?;
        here.next().is_none().then_some(sample.time)
    }

    /// The composition time of the sample of a fragment that starts at `start`.
    fn time_in_a_run<R: Read + Seek>(
        &mut self,
        file: &mut R,
        start: u64,
    ) -> io::Result<Option<i64>> {
        let after = self.runs.partition_point(|run| run.start <= start);
        let Some(index) = after.checked_sub(1) else {
            return Ok(None);
        };
        let run = &self.runs[index];
        if start >= run.end {
            return Ok(None);
        }
        let open = match self.open.take() {
            Some(open) if open.run == index && open.start <= start => open,
            _ => OpenRun {
                run: index,
                fields: run.fields(file)?,
                next: 0,
                start: run.start,
                decoding_time: run.decoding_time,
            },
        };
        let open = self.open.insert(open);
        while open.next < run.header.count && open.start <= start {
            let sample = run.sample(&open.fields, open.next);
            if open.start == start && sample.size > 0 {
                return Ok(open
                    .decoding_time
                    .checked_add(i64::from(sample.composition_offset)));
            }
            // `Run::measure` added all of them up without an overflow.
            open.next += 1;
            open.start += u64::from(sample.size);
            open.decoding_time += i64::from(sample.duration);
        }
        Ok(None)
    }
}

/// What the fragments read so far say about one track.
struct Fragments {
    track_id: u32,
    /// The defaults of each track, by its number.
    defaults: Vec<(u32, Defaults)>,
    runs: Vec<Run>,
    /// The decoding time after the last sample, `None` where it is not known.
    decoding_time: Option<i64>,
    /// The largest negative offset up to the first fragment with samples of the track.
    first_shift: Option<i64>,
    largest_shift: i64,
    /// The first thing found that hides the time or the place of a sample, but no offset.
    fault: Option<io::Error>,
}

/// What the `tfhd` box of a track fragment states.
#[derive(Clone, Copy)]
struct TrackHeader {
    track_id: u32,
    /// Where the data offsets of its runs count from.
    base: u64,
    defaults: Defaults,
}

impl Fragments {
    /// Reads the runs of a `moof` box, up to the first that FFmpeg refuses, with which it leaves the
    /// box (`mov_read_default` in `libavformat/mov.c`).
    fn take<R: Read + Seek>(
        &mut self,
        file: &mut R,
        fragment: &BoxHeader,
        length: u64,
    ) -> io::Result<()> {
        // Where the data of the run before ends, the default base of the next track.
        let mut data_end = fragment.start;
        // FFmpeg keeps the track before where a `traf` box names none that it knows.
        let mut header = None;
        let mut boxes = fragment.body();
        // FFmpeg also leaves the box at a `tfhd` box of the track 0.
        'moof: while let Some(track) = find_box(file, &mut boxes, length, *b"traf")? {
            let mut inside = track.body();
            while let Some(inside) = BoxHeader::next(file, &mut inside, length)? {
                match &inside.kind {
                    b"tfhd" => {
                        if read_at(file, &inside, 4)? == [0; 4] {
                            self.fault.get_or_insert(invalid(
                                "an MP4 tfhd box is of the track 0".to_owned(),
                            ));
                            break 'moof;
                        }
                        header = self
                            .track_header(file, &inside, fragment.start, data_end)?
                            .or(header);
                    }
                    b"tfdt" if header.is_some_and(|header| header.track_id == self.track_id) => {
                        let time = decoding_time(file, &inside);
                        self.decoding_time = self.unless_damaged(time)?;
                    }
                    b"trun" => {
                        let run = self.run(file, &inside, header, length);
                        match self.unless_damaged(run)? {
                            Some(end) => data_end = end.unwrap_or(data_end),
                            None => break 'moof,
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.first_shift.is_none() && !self.runs.is_empty() {
            self.first_shift = Some(self.largest_shift);
        }
        Ok(())
    }

    /// What was read, or `None` for damage, which is kept for a file whose times need it.
    fn unless_damaged<T>(&mut self, read: io::Result<T>) -> io::Result<Option<T>> {
        match read {
            Ok(read) => Ok(Some(read)),
            Err(error) if error.kind() == ErrorKind::InvalidData => {
                self.fault.get_or_insert(error);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// The defaults of a track fragment, `None` for a track without a `trex` box, which FFmpeg passes
    /// over. `data_end` is where the data before it ends.
    fn track_header<R: Read + Seek>(
        &mut self,
        file: &mut R,
        header: &BoxHeader,
        fragment: u64,
        data_end: u64,
    ) -> io::Result<Option<TrackHeader>> {
        const BASE_DATA_OFFSET: u32 = 0x01;
        const SAMPLE_DESCRIPTION: u32 = 0x02;
        const DEFAULT_DURATION: u32 = 0x08;
        const DEFAULT_SIZE: u32 = 0x10;
        const DEFAULT_BASE_IS_MOOF: u32 = 0x02_0000;

        let flags = u32::from_be_bytes(read_at(file, header, 0)?);
        let track_id = u32::from_be_bytes(read_at(file, header, 4)?);
        let known = self.defaults.iter().find(|(id, _)| *id == track_id);
        let Some(&(_, mut defaults)) = known else {
            self.fault.get_or_insert(invalid(format!(
                "an MP4 traf box is of the track {track_id}, which no trex box names"
            )));
            return Ok(None);
        };
        let mut at = 8;
        let base = if flags & BASE_DATA_OFFSET != 0 {
            at += 8;
            u64::from_be_bytes(read_at(file, header, 8)?)
        } else if flags & DEFAULT_BASE_IS_MOOF != 0 {
            fragment
        } else {
            data_end
        };
        if flags & SAMPLE_DESCRIPTION != 0 {
            at += 4;
        }
        for (flag, default) in [
            (DEFAULT_DURATION, &mut defaults.duration),
            (DEFAULT_SIZE, &mut defaults.size),
        ] {
            if flags & flag != 0 {
                *default = u32::from_be_bytes(read_at(file, header, at)?);
                at += 4;
            }
        }
        Ok(Some(TrackHeader {
            track_id,
            base,
            defaults,
        }))
    }

    /// Reads a `trun` box and gives where its data ends, `None` for a run without samples. An error of
    /// the kind [`ErrorKind::InvalidData`] is for a run FFmpeg refuses before it reads an offset.
    fn run<R: Read + Seek>(
        &mut self,
        file: &mut R,
        run: &BoxHeader,
        track: Option<TrackHeader>,
        length: u64,
    ) -> io::Result<Option<u64>> {
        let track = track.ok_or_else(|| {
            invalid("an MP4 trun box comes before a tfhd box of a known track".to_owned())
        })?;
        let header = RunHeader::read(file, run)?;
        let count = header.count;
        if count == 0 {
            return Ok(None);
        }
        if count > length || (header.present & RunHeader::SIZES == 0 && track.defaults.size == 0) {
            return Err(invalid(format!(
                "an MP4 trun box states {count} samples of no size, or more than the file can hold"
            )));
        }
        let selected = track.track_id == self.track_id;
        if selected && self.decoding_time.is_none() {
            self.fault.get_or_insert(invalid(
                "an MP4 traf box of the video track states no decoding time (tfdt), and the \
                 sample table times the pictures before it"
                    .to_owned(),
            ));
        }
        let start = track.base.checked_add_signed(i64::from(header.data_offset));
        let mut run = Run {
            start: start.unwrap_or(0),
            end: 0,
            decoding_time: self.decoding_time.filter(|_| selected).unwrap_or(0),
            header,
            defaults: track.defaults,
        };
        let (after, shift) = run.measure(file)?;
        let after = after.and_then(|after| start.map(|_| after).ok_or_else(too_large));
        let after = self.unless_damaged(after)?;
        if selected && after.is_none() && self.first_shift.is_none() {
            // FFmpeg may read only a part of such a run.
            self.first_shift = Some(self.largest_shift);
        }
        let end = run.end;
        if selected {
            self.decoding_time = self.decoding_time.and(after);
            self.largest_shift = self.largest_shift.max(shift);
            self.runs.push(run);
        }
        Ok(Some(end))
    }
}

/// The decoding time a `tfdt` box states.
fn decoding_time<R: Read + Seek>(file: &mut R, header: &BoxHeader) -> io::Result<i64> {
    let [version] = read_at(file, header, 0)?;
    if version == 0 {
        return Ok(i64::from(u32::from_be_bytes(read_at(file, header, 4)?)));
    }
    i64::try_from(u64::from_be_bytes(read_at(file, header, 4)?))
        .map_err(|_| invalid("an MP4 tfdt box states a decoding time too large to read".to_owned()))
}

/// The number and the sample defaults of each track with a `trex` box.
fn defaults<R: Read + Seek>(
    file: &mut R,
    movie: &BoxHeader,
    length: u64,
) -> io::Result<Vec<(u32, Defaults)>> {
    let Some(extends) = find_box(file, &mut movie.body(), length, *b"mvex")? else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    let mut boxes = extends.body();
    while let Some(track) = find_box(file, &mut boxes, length, *b"trex")? {
        // The version and the flags, the track, its sample description, and the defaults.
        let mut field = |at| read_at(file, &track, at).map(u32::from_be_bytes);
        found.push((
            field(4)?,
            Defaults {
                duration: field(12)?,
                size: field(16)?,
            },
        ));
    }
    Ok(found)
}

/// The sample table of the track in the `moov` box and how many samples it holds, `None` where it
/// holds none, as in most fragmented files.
fn table_of<R: Read + Seek>(
    file: &mut R,
    movie: &BoxHeader,
    length: u64,
    track_id: u32,
) -> io::Result<Option<(BoxHeader, u64)>> {
    let mut boxes = movie.body();
    while let Some(track) = find_box(file, &mut boxes, length, *b"trak")? {
        let Some((_, samples)) = sample_table(file, &track, length, track_id)? else {
            continue;
        };
        let sizes = sample_sizes(file, &samples, length)?;
        let count = stored_samples(file, &sizes)?.map_err(invalid)?;
        return Ok((count > 0).then_some((samples, count)));
    }
    Err(missing_in_track("tkhd"))
}

/// The samples of a sample table with their composition times, in the order of the file. `listed`
/// holds where each sample starts and its decoding time in FFmpeg's index, which starts `shift`
/// before 0 (`mov_build_index` in `libavformat/mov.c`).
fn with_offsets<R: Read + Seek>(
    file: &mut R,
    samples: &BoxHeader,
    length: u64,
    listed: &[(u64, i64)],
    shift: i64,
) -> io::Result<Vec<ListedSample>> {
    let stored = match find_box(file, &mut samples.body(), length, *b"ctts")? {
        Some(table) => {
            let entries = u32::from_be_bytes(read_at(file, &table, 4)?);
            let held = table.after(8);
            let bytes = usize::try_from(held.end - held.start).map_err(|_| too_large())?;
            let mut stored = bytes_at(file, held.start, bytes)?;
            stored.truncate(
                usize::try_from(entries)
                    .map_or(bytes, |entries| entries.saturating_mul(8).min(bytes)),
            );
            stored
        }
        None => Vec::new(),
    };
    let fields = stored.as_chunks::<4>().0.as_chunks::<2>().0;
    let mut offsets = fields.iter().flat_map(|entry| {
        let [count, offset] = entry.map(i32::from_be_bytes);
        // FFmpeg leaves out an entry whose count is no positive signed number.
        std::iter::repeat_n(offset, usize::try_from(count).unwrap_or(0))
    });
    let mut placed = listed
        .iter()
        .map(|&(start, decoding_time)| {
            let offset = i64::from(offsets.next().unwrap_or(0));
            let time = decoding_time
                .checked_add(shift)
                .and_then(|time| time.checked_add(offset))
                .ok_or_else(too_large)?;
            Ok(ListedSample { start, time })
        })
        .collect::<io::Result<Vec<_>>>()?;
    placed.sort_by_key(|sample| sample.start);
    Ok(placed)
}

/// Whether FFmpeg can read a fragment only when it gets there (`mov_read_sidx` and `mov_read_mfra` in
/// `libavformat/mov.c`): with an index of the fragments (`sidx`) that ends where the file does, or
/// where its random access index (`mfra`) starts. An index before each fragment counts by its last one.
/// FFmpeg also takes a `sidx` box inside another box, and goes by the `mfra` box after a mark of the
/// Anevia packager. Both count without a closer look, because the check of each packet stands either way.
/// A box that does not fit ends the search, as it ends FFmpeg's.
fn reads_fragments_late<R: Read + Seek>(file: &mut R, length: u64) -> io::Result<bool> {
    const ANEVIA: &[u8] = b"Anevia\x1A\x1A";

    let mut boxes = 0..length;
    loop {
        let inside = match BoxHeader::next(file, &mut boxes, length) {
            Ok(Some(inside)) => inside,
            Ok(None) => return Ok(false),
            Err(error) if error.kind() == ErrorKind::InvalidData => return Ok(false),
            Err(error) => return Err(error),
        };
        let late = match &inside.kind {
            b"mdat" => false,
            b"sidx" => reaches_the_end(file, &inside, length)?,
            b"free" => bytes_at(file, inside.body, ANEVIA.len())? == ANEVIA,
            _ => position_of(file, inside.body(), *b"sidx")?.is_some(),
        };
        if late {
            return Ok(true);
        }
    }
}

/// Whether a `sidx` box lists the parts of the file up to its end or up to its `mfra` box. A box that
/// is too short for what it states counts too, because FFmpeg reads the rest from the bytes after it.
fn reaches_the_end<R: Read + Seek>(
    file: &mut R,
    index: &BoxHeader,
    length: u64,
) -> io::Result<bool> {
    /// The highest bit of the size of a part that is an index of its own.
    const IS_AN_INDEX: u32 = 0x8000_0000;
    /// The longest `sidx` box: 32 bytes and 12 for each of 65,535 parts.
    const LONGEST: u64 = 32 + 12 * 65_535;

    let held = index.body();
    let bytes = bytes_at(
        file,
        held.start,
        usize::try_from((held.end - held.start).min(LONGEST)).unwrap_or(0),
    )?;
    // The version and the flags, the track, the timescale, the time and the offset of the first
    // part, two reserved bytes and the count.
    let (first_offset, count_at) = match bytes.first() {
        None => return Ok(true),
        Some(0) => (16..20, 22),
        Some(1) => (20..28, 30),
        // FFmpeg reads no other version.
        Some(_) => return Ok(false),
    };
    let (Some(first_offset), Some(&[high, low])) =
        (bytes.get(first_offset), bytes.get(count_at..count_at + 2))
    else {
        return Ok(true);
    };
    let count = usize::from(u16::from_be_bytes([high, low]));
    // FFmpeg takes an index for complete only where its first part follows it at once.
    if count == 0 || first_offset.iter().any(|byte| *byte != 0) {
        return Ok(false);
    }
    let mut end = index.end;
    let mut parts = bytes[count_at + 2..].as_chunks::<12>().0.iter();
    for _ in 0..count {
        let Some(&[a, b, c, d, ..]) = parts.next() else {
            return Ok(true);
        };
        let size = u32::from_be_bytes([a, b, c, d]);
        if size & IS_AN_INDEX != 0 {
            return Ok(false);
        }
        end = end.saturating_add(u64::from(size));
    }
    // The last four bytes of an `mfra` box state its size.
    let last = length.checked_sub(4).map(|at| bytes_at(file, at, 4));
    let access_index = last
        .transpose()?
        .and_then(|bytes| Some(u32::from_be_bytes(bytes.try_into().ok()?)))
        .unwrap_or(0);
    Ok(end == length || end.checked_add(u64::from(access_index)) == Some(length))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const DURATION: u32 = 512;
    const SIZE: u32 = 10;
    /// A `trun` box with a data offset and the composition offset of each sample.
    const OFFSETS: u32 = 0x0100_0801;
    /// A `trun` box with a data offset, and the size and the composition offset of each sample.
    const SIZES_AND_OFFSETS: u32 = 0x0100_0a01;

    fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap();
        [&size.to_be_bytes()[..], &kind, body].concat()
    }

    fn of_words(kind: [u8; 4], words: &[u32]) -> Vec<u8> {
        let body: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        boxed(kind, &body)
    }

    /// A movie with the video track 1 and the sound track 2, whose sample tables hold `tables` and
    /// nothing. The `trex` boxes give every sample [`DURATION`] and [`SIZE`].
    fn movie(tables: &[Vec<u8>]) -> Vec<u8> {
        let track = |id, tables: &[Vec<u8>]| {
            let information = boxed(*b"minf", &boxed(*b"stbl", &tables.concat()));
            let header = of_words(*b"mdhd", &[0, 0, 0, 12_800, 0, 0]);
            let media = boxed(*b"mdia", &[header, information].concat());
            let header = of_words(*b"tkhd", &[0, 0, 0, id, 0, 0]);
            boxed(*b"trak", &[header, media].concat())
        };
        let extends = |id| of_words(*b"trex", &[0, id, 1, DURATION, SIZE, 0]);
        let empty = [of_words(*b"stsz", &[0, 0, 0])];
        let body = [
            track(1, if tables.is_empty() { &empty } else { tables }),
            track(2, &empty),
            boxed(*b"mvex", &[extends(1), extends(2)].concat()),
        ];
        boxed(*b"moov", &body.concat())
    }

    /// A `traf` box whose base is the start of its `moof` box.
    fn track_fragment(id: u32, decoding_time: Option<u32>, runs: &[Vec<u8>]) -> Vec<u8> {
        let header = of_words(*b"tfhd", &[0x02_0000, id]);
        let time = decoding_time.map(|time| of_words(*b"tfdt", &[0, time]));
        boxed(
            *b"traf",
            &[header, time.unwrap_or_default(), runs.concat()].concat(),
        )
    }

    /// A `trun` box that states `count` samples and whose data start `at` bytes after the base.
    fn run(flags: u32, count: u32, at: u32, fields: &[u32]) -> Vec<u8> {
        of_words(*b"trun", &[&[flags, count, at], fields].concat())
    }

    /// A `moof` box of the track 1 with a run of samples of [`SIZE`] bytes with the composition
    /// offsets `offsets`, and its media data.
    fn fragment(decoding_time: u32, offsets: &[i32]) -> Vec<u8> {
        let count = u32::try_from(offsets.len()).unwrap();
        let fields: Vec<u32> = offsets
            .iter()
            .map(|offset| offset.cast_unsigned())
            .collect();
        let of = |at| {
            let run = run(OFFSETS, count, at, &fields);
            boxed(*b"moof", &track_fragment(1, Some(decoding_time), &[run]))
        };
        let length = u32::try_from(of(0).len()).unwrap();
        [of(length + 8), media(offsets.len())].concat()
    }

    /// The media data of `count` samples.
    fn media(count: usize) -> Vec<u8> {
        boxed(*b"mdat", &vec![7; count * SIZE as usize])
    }

    /// An index of parts of the lengths `parts`, the first of which starts `first_offset` bytes
    /// after it.
    fn index(first_offset: u32, parts: &[u32]) -> Vec<u8> {
        let count = u32::try_from(parts.len()).unwrap();
        let fields: Vec<u32> = parts.iter().flat_map(|part| [*part, 0, 0]).collect();
        let words = [&[0, 1, 12_800, 0, first_offset, count], &fields[..]].concat();
        of_words(*b"sidx", &words)
    }

    /// A movie, a complete index of `fragments` and the fragments.
    fn indexed(fragments: &[Vec<u8>]) -> Vec<u8> {
        [
            movie(&[]),
            index(0, &lengths(fragments)),
            fragments.concat(),
        ]
        .concat()
    }

    fn lengths(parts: &[Vec<u8>]) -> Vec<u32> {
        parts
            .iter()
            .map(|part| u32::try_from(part.len()).unwrap())
            .collect()
    }

    /// 2 frames without an offset, and 3 whose largest negative offset is one frame.
    fn growing() -> [Vec<u8>; 2] {
        [fragment(0, &[0, 0]), fragment(1024, &[0, 512, -512])]
    }

    fn read(file: &[u8]) -> io::Result<Option<FragmentTimes>> {
        listed(file, &[])
    }

    fn listed(file: &[u8], index: &[(u64, i64)]) -> io::Result<Option<FragmentTimes>> {
        FragmentTimes::read(&mut Cursor::new(file), file.len() as u64, 1, |count| {
            index.iter().copied().take(count).collect()
        })
    }

    fn is_damaged(result: io::Result<Option<FragmentTimes>>) -> bool {
        result.is_err_and(|error| error.kind() == ErrorKind::InvalidData)
    }

    /// Where the media data of each `mdat` box start.
    fn data_of(file: &[u8]) -> Vec<u64> {
        let kind = file.windows(4).enumerate();
        kind.filter(|(_, kind)| kind == b"mdat")
            .map(|(at, _)| at as u64 + 4)
            .collect()
    }

    #[test]
    fn a_sample_goes_back_by_what_its_fragment_added() {
        let file = indexed(&growing());
        let data = data_of(&file);
        let mut times = read(&file).unwrap().expect("two shifts");
        assert_eq!((times.first_shift, times.largest_shift), (0, 512));
        let mut corrected = |start, pts| {
            times
                .corrected(&mut Cursor::new(&file), start, pts)
                .unwrap()
        };
        assert_eq!(corrected(data[0], 0), Some(0));
        assert_eq!(corrected(data[0] + 10, 512), Some(512));
        // The samples of the second fragment, each 512 later than its composition time.
        assert_eq!(corrected(data[1], 1536), Some(1024));
        assert_eq!(corrected(data[1] + 10, 2560), Some(2048));
        assert_eq!(corrected(data[1] + 20, 2048), Some(1536));
        // A look back, as after a seek.
        assert_eq!(corrected(data[0] + 10, 512), Some(512));
        // FFmpeg may have read the second fragment before it returned the first one's samples.
        assert_eq!(corrected(data[0], 512), Some(0));
        // No sample starts there, and FFmpeg cannot have moved one so far or to an earlier time.
        assert_eq!(corrected(data[1] + 5, 1536), None);
        assert_eq!(corrected(data[1] + 30, 1536), None);
        assert_eq!(corrected(0, 0), None);
        assert_eq!(corrected(data[1], 1537), None);
        assert_eq!(corrected(data[1], 1023), None);
        assert_eq!(corrected(data[1], i64::MIN), None);
    }

    #[test]
    fn the_first_fragment_keeps_its_own_shift() {
        let file = indexed(&[fragment(0, &[0, -256]), fragment(1024, &[-512, -1024])]);
        let data = data_of(&file);
        let mut times = read(&file).unwrap().expect("two shifts");
        assert_eq!((times.first_shift, times.largest_shift), (256, 1024));
        let second = times.corrected(&mut Cursor::new(&file), data[1], 1536);
        assert_eq!(second.unwrap(), Some(1024 - 512 + 256));
    }

    #[test]
    fn one_shift_for_all_samples_is_left_alone() {
        let equal = [fragment(0, &[0, -512]), fragment(1024, &[-512, 0])];
        let falling = [fragment(0, &[0, -512]), fragment(1024, &[-256, 0])];
        for fragments in [equal, falling] {
            assert!(read(&indexed(&fragments)).unwrap().is_none());
        }
        // FFmpeg reads all fragments first where no index reaches the end of the file.
        let fragments = growing();
        let [first, second] = lengths(&fragments)[..] else {
            panic!("two fragments");
        };
        let without = [movie(&[]), fragments.concat()].concat();
        assert!(read(&without).unwrap().is_none());
        for index in [
            index(0, &[first]),
            index(0, &[first, second - 1]),
            index(0, &[first, second + 1]),
            index(4, &[first, second]),
            index(0, &[first, second | 0x8000_0000]),
            index(0, &[]),
            boxed(*b"sidx", &[2; 32]),
        ] {
            let file = [movie(&[]), index, fragments.concat()].concat();
            assert!(read(&file).unwrap().is_none());
        }
        // No movie box, and one that announces no fragments.
        assert!(read(&fragments.concat()).unwrap().is_none());
        let plain = [boxed(*b"moov", &[]), fragments.concat()].concat();
        assert!(read(&plain).unwrap().is_none());
    }

    #[test]
    fn an_index_can_end_at_the_random_access_index() {
        let fragments = growing();
        let sized = |size| {
            let access = of_words(*b"mfra", &[0, 0, size]);
            let index = index(0, &lengths(&fragments));
            [movie(&[]), index, fragments.concat(), access].concat()
        };
        assert!(read(&sized(20)).unwrap().is_some());
        assert!(read(&sized(24)).unwrap().is_none());
        assert!(read(&sized(u32::MAX)).unwrap().is_none());
    }

    #[test]
    fn an_index_in_another_box_and_the_mark_of_a_packager_count() {
        let fragments = growing();
        let file = |start: Vec<u8>| [start, fragments.concat()].concat();
        let index = index(0, &lengths(&fragments));
        let marked = |mark: &[u8]| [boxed(*b"free", mark), movie(&[])].concat();
        let beside = |kind| [movie(&[]), boxed(kind, &index)].concat();
        assert!(read(&file(beside(*b"udta"))).unwrap().is_some());
        assert!(read(&file(marked(b"Anevia\x1A\x1A"))).unwrap().is_some());
        // Neither lies there.
        assert!(read(&file(beside(*b"mdat"))).unwrap().is_none());
        assert!(read(&file(marked(b"Anevia"))).unwrap().is_none());
    }

    #[test]
    fn the_last_index_of_a_fragment_counts() {
        let [first, second] = growing();
        let before = |fragment: &Vec<u8>| index(0, &lengths(std::slice::from_ref(fragment)));
        let file = [
            movie(&[]),
            before(&first),
            first.clone(),
            before(&second),
            second,
        ]
        .concat();
        assert!(read(&file).unwrap().is_some());
    }

    #[test]
    fn pictures_of_the_sample_table_and_of_fragments_get_their_composition_times() {
        // Two pictures of the table, the second shown first. FFmpeg's index starts 512 early.
        let offsets = of_words(
            *b"ctts",
            &[0x0100_0000, 2, 1, 512, 1, (-512_i32).cast_unsigned()],
        );
        let movie = movie(&[of_words(*b"stsz", &[0, SIZE, 2]), offsets]);
        let file = [movie, media(2), fragment(1024, &[0, 0])].concat();
        let data = data_of(&file);
        let entries = [(data[0], -512), (data[0] + 10, 0)];
        let mut times = listed(&file, &entries).unwrap().expect("two shifts");
        assert_eq!((times.first_shift, times.largest_shift), (0, 512));
        let mut corrected = |start, pts| {
            times
                .corrected(&mut Cursor::new(&file), start, pts)
                .unwrap()
        };
        assert_eq!(corrected(data[0], 512), Some(512));
        assert_eq!(corrected(data[0] + 10, 0), Some(0));
        assert_eq!(corrected(data[1], 1536), Some(1024));
        assert_eq!(corrected(data[1] + 10, 2048), Some(1536));
        // An index that lacks a picture of the table, and no negative offset in the table.
        assert!(is_damaged(listed(&file, &entries[..1])));
        assert!(listed(&file, &[(data[0], 0)]).unwrap().is_none());
    }

    #[test]
    fn a_fragment_after_a_sample_table_needs_a_decoding_time_only_where_the_offsets_grow() {
        let file = |offset: i32| {
            let run = run(OFFSETS, 1, 0, &[offset.cast_unsigned()]);
            let fragment = boxed(*b"moof", &track_fragment(1, None, &[run]));
            let movie = movie(&[of_words(*b"stsz", &[0, SIZE, 1])]);
            let index = index(0, &lengths(std::slice::from_ref(&fragment)));
            [movie, index, fragment].concat()
        };
        assert!(is_damaged(listed(&file(-512), &[(0, 0)])));
        for offset in [0, 512] {
            assert!(listed(&file(offset), &[(0, 0)]).unwrap().is_none());
        }
    }

    #[test]
    fn the_sizes_and_times_a_run_states_are_added_up() {
        // The sound of the first fragment lies before the picture in its data.
        let length =
            |traf: &[Vec<u8>]| u32::try_from(boxed(*b"moof", &traf.concat()).len()).unwrap();
        let tracks = |at| {
            [
                track_fragment(2, Some(0), &[run(0x201, 1, at, &[4])]),
                track_fragment(
                    1,
                    Some(0),
                    &[
                        run(SIZES_AND_OFFSETS, 2, at + 4, &[3, 0, 5, 512]),
                        run(0x201, 1, at + 12, &[2]),
                    ],
                ),
            ]
        };
        let at = length(&tracks(0)) + 8;
        let first = [
            boxed(*b"moof", &tracks(at).concat()),
            boxed(*b"mdat", &[7; 14]),
        ]
        .concat();
        let file = indexed(&[first, fragment(1536, &[-512])]);
        let data = data_of(&file);
        let mut times = read(&file).unwrap().expect("two shifts");
        for (start, pts) in [(4, 0), (7, 1024), (12, 1024)] {
            let corrected = times.corrected(&mut Cursor::new(&file), data[0] + start, pts);
            assert_eq!(corrected.unwrap(), Some(pts), "{start}");
        }
        let sound = times.corrected(&mut Cursor::new(&file), data[0], 0);
        assert_eq!(sound.unwrap(), None);
    }

    /// A file whose second fragment holds `track`. The offsets grow in the third one if `grows`.
    fn with_a_second(track: &[u8], grows: bool) -> Vec<u8> {
        let last = fragment(2048, &[0, if grows { -512 } else { 0 }]);
        let second = [boxed(*b"moof", track), media(2)].concat();
        indexed(&[fragment(0, &[0, 0]), second, last])
    }

    #[test]
    fn crafted_values_give_an_error_only_where_the_offsets_grow() {
        let one = |run| track_fragment(1, Some(1024), &[run]);
        // What a `tfhd` box holds after its flags and the track, and the decoding time in 64 bits.
        let stated = |flags, fields: &[u32], time: [u32; 2]| {
            let header = of_words(*b"tfhd", &[&[flags, 1], fields].concat());
            let time = of_words(*b"tfdt", &[&[0x0100_0000], &time[..]].concat());
            let run = run(OFFSETS, 1, 0, &[0]);
            boxed(*b"traf", &[header, time, run].concat())
        };
        for (what, track) in [
            ("a huge count", one(run(OFFSETS, u32::MAX, 0, &[0]))),
            ("a huge count without fields", one(run(1, u32::MAX, 0, &[]))),
            ("a sample of no size", stated(0x02_0010, &[0], [0, 1024])),
            ("data before the file", one(run(OFFSETS, 1, 1 << 31, &[0]))),
            ("the same bytes twice", {
                let run = run(OFFSETS, 2, 0, &[0, 0]);
                track_fragment(1, Some(1024), &[run.clone(), run])
            }),
            (
                "a decoding time past 63 bits",
                stated(0x02_0000, &[], [u32::MAX, u32::MAX]),
            ),
            (
                "a decoding time that overflows",
                stated(0x02_0000, &[], [i32::MAX.cast_unsigned(), u32::MAX]),
            ),
            (
                "a base at the end of all numbers",
                stated(1, &[u32::MAX, u32::MAX], [0, 1024]),
            ),
            (
                "a track without a trex box",
                track_fragment(3, Some(0), &[run(OFFSETS, 1, 0, &[0])]),
            ),
            (
                "the track 0",
                track_fragment(0, Some(0), &[run(OFFSETS, 1, 0, &[0])]),
            ),
            ("no tfhd box", boxed(*b"traf", &run(OFFSETS, 1, 0, &[0]))),
        ] {
            assert!(is_damaged(read(&with_a_second(&track, true))), "{what}");
            let steady = read(&with_a_second(&track, false));
            assert!(steady.expect(what).is_none(), "{what}");
        }
        // Boxes that do not fit into one another can hide an offset.
        let mut wide = one(run(OFFSETS, 1, 0, &[0]));
        let at = wide.windows(4).position(|kind| kind == b"trun").unwrap();
        wide[at - 1] += 1;
        assert!(is_damaged(read(&with_a_second(&wide, false))));
    }

    #[test]
    fn a_run_whose_times_overflow_does_not_hide_that_the_offsets_grow() {
        let header = of_words(*b"tfhd", &[0x02_0000, 1]);
        let time = of_words(*b"tfdt", &[0x0100_0000, i32::MAX.cast_unsigned(), u32::MAX]);
        let run = run(OFFSETS, 2, 0, &[0, (-512_i32).cast_unsigned()]);
        let first = [
            boxed(*b"moof", &boxed(*b"traf", &[header, time, run].concat())),
            media(2),
        ];
        assert!(is_damaged(read(&indexed(&[
            first.concat(),
            fragment(1024, &[-512])
        ]))));
    }

    #[test]
    fn a_damaged_run_of_another_track_matters_only_where_the_offsets_grow() {
        let other = track_fragment(
            2,
            Some(0),
            &[run(OFFSETS, 9, 0, &[(-512_i32).cast_unsigned()])],
        );
        assert!(read(&with_a_second(&other, false)).unwrap().is_none());
        assert!(is_damaged(read(&with_a_second(&other, true))));
    }

    #[test]
    fn an_index_that_states_more_parts_than_it_holds_counts() {
        let fragments = growing();
        let mut short = index(0, &lengths(&fragments));
        short[8 + 22] = 1;
        let file = |fragments: &[Vec<u8>]| [movie(&[]), short.clone(), fragments.concat()].concat();
        assert!(read(&file(&fragments)).unwrap().is_some());
        assert!(read(&file(&fragments[..1])).unwrap().is_none());
        for held in [0, 20] {
            let cut = boxed(*b"sidx", &vec![0; held]);
            let file = [movie(&[]), cut, fragments.concat()].concat();
            assert!(read(&file).unwrap().is_some());
        }
    }

    #[test]
    fn the_least_offset_there_is_does_not_overflow() {
        let file = indexed(&[fragment(0, &[0, 0]), fragment(1024, &[i32::MIN])]);
        let data = data_of(&file);
        let mut times = read(&file).unwrap().expect("two shifts");
        assert_eq!(times.largest_shift, 1 << 31);
        let mut corrected = |pts| {
            times
                .corrected(&mut Cursor::new(&file), data[1], pts)
                .unwrap()
        };
        assert_eq!(corrected(1024), Some(1024 - (1 << 31)));
        assert_eq!(corrected(1025), None);
        assert_eq!(corrected(i64::MAX), None);
    }
}
