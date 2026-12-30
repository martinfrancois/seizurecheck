//! The layout of an ASF file, and the frames of its video that its data packets hold.
//!
//! FFmpeg's ASF reader (`libavformat/asfdec_f.c`) takes the padding a data packet states as part
//! of the packet length it states. GStreamer's `asfmux` writes a packet length without the
//! padding, so FFmpeg reads less of a short packet than it holds and leaves out the frames in the
//! rest, without logging anything. For codecs FFmpeg does not parse, each media object is a
//! frame. For H.264, HEVC and MPEG video, count picture starts in complete objects instead,
//! because a header-only object is not a frame. Where FFmpeg hands on fewer, there is no verdict.
//! The bounded coded-picture reading is in
//! `docs/adr/0243-count-coded-pictures-in-asf-media-objects.md`. The original object count is in
//! `docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md`.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::file_bytes::{bytes_at, le32, le64};
use crate::h264::{Bits, split_at_start_codes, units};
use crate::mpeg_video::holds_a_sequence_header;

/// FFmpeg's name for the ASF container.
pub(crate) const NAME: &str = "asf";

/// The GUIDs of the ASF objects read, as the bytes the file stores.
pub(crate) const HEADER: [u8; 16] = guid(
    0x75B2_2630,
    0x668E,
    0x11CF,
    [0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C],
);
pub(crate) const FILE_PROPERTIES: [u8; 16] = guid(
    0x8CAB_DCA1,
    0xA947,
    0x11CF,
    [0x8E, 0xE4, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65],
);
pub(crate) const DATA: [u8; 16] = guid(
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

/// The most bytes of the header object read.
const MOST_HEADER_BYTES: u64 = 1 << 20;

/// The bytes of the Data Object before its first packet: GUID, size, file ID, packet count and 2
/// reserved bytes.
const DATA_HEADER: u64 = 50;

/// The smallest size of the Data Object that FFmpeg's reader takes as stated (`asf_read_header`
/// in `libavformat/asfdec_f.c`). It reads a smaller one, such as the 50 bytes of a file written
/// to a pipe, as no size, and the packets as running to the end of the file.
const SMALLEST_DATA_SIZE: u64 = 100;

/// The flag of the File Properties Object of a file written as it was sent, whose counts are 0.
const BROADCAST: u32 = 1;

/// What the File Properties Object of an ASF file states.
pub(crate) struct Properties {
    /// The data packets count.
    pub(crate) packets: u64,
    /// Milliseconds to subtract from the presentation times of media objects.
    preroll: u64,
    /// Whether the file was written as it was sent.
    pub(crate) broadcast: bool,
    /// The size of every data packet, where the smallest and the largest are the same and not 0,
    /// as ASF requires.
    pub(crate) packet_size: Option<u32>,
    /// The size of the header object, after which the Data Object starts.
    header_size: u64,
}

/// The whole data packets an ASF file holds.
pub(crate) struct DataPackets {
    /// The byte the first packet starts at.
    pub(crate) first: u64,
    /// How many whole packets the Data Object has in the file.
    pub(crate) whole: u64,
    /// The size of each.
    pub(crate) size: u32,
}

/// What the File Properties Object states, `None` where the file starts with no ASF header
/// object, or the header object holds no File Properties Object.
pub(crate) fn properties<R: Read + Seek>(file: &mut R) -> io::Result<Option<Properties>> {
    let start = bytes_at(file, 0, 30)?;
    if start.get(0..16) != Some(&HEADER[..]) {
        return Ok(None);
    }
    let Some(header_size) = le64(&start, 16).filter(|&size| size <= MOST_HEADER_BYTES) else {
        return Ok(None);
    };
    let header = bytes_at(file, 0, usize::try_from(header_size).unwrap_or(0))?;
    let mut objects = header.get(30..).unwrap_or_default();
    let mut properties = None;
    while let (Some(id), Some(size)) = (objects.get(0..16), le64(objects, 16)) {
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        if id == FILE_PROPERTIES {
            properties = objects.get(..size.min(objects.len()));
        }
        if size < 24 {
            break;
        }
        objects = objects.get(size..).unwrap_or_default();
    }
    let Some(properties) = properties else {
        return Ok(None);
    };
    // After the GUID and the size: file ID, file size, creation date, packets count, play
    // and send duration, preroll, flags, smallest and largest packet size.
    let (Some(packets), Some(preroll), Some(flags), Some(smallest), Some(largest)) = (
        le64(properties, 56),
        le64(properties, 80),
        le32(properties, 88),
        le32(properties, 92),
        le32(properties, 96),
    ) else {
        return Ok(None);
    };
    Ok(Some(Properties {
        packets,
        preroll,
        broadcast: flags & BROADCAST != 0,
        packet_size: (smallest == largest && smallest > 0).then_some(smallest),
        header_size,
    }))
}

impl Properties {
    /// The whole data packets of a file of `length` bytes, `None` where the packets have no one
    /// size or no Data Object follows the header object.
    pub(crate) fn data_packets<R: Read + Seek>(
        &self,
        file: &mut R,
        length: u64,
    ) -> io::Result<Option<DataPackets>> {
        let Some(size) = self.packet_size else {
            return Ok(None);
        };
        let data = bytes_at(file, self.header_size, 24)?;
        if data.get(0..16) != Some(&DATA[..]) {
            return Ok(None);
        }
        let first = self.header_size + DATA_HEADER;
        let end = le64(&data, 16)
            .filter(|&data_size| !self.broadcast && data_size >= SMALLEST_DATA_SIZE)
            .map_or(length, |data_size| {
                self.header_size.saturating_add(data_size).min(length)
            });
        Ok(Some(DataPackets {
            first,
            whole: end.saturating_sub(first) / u64::from(size),
            size,
        }))
    }
}

/// The pictures of ASF stream `stream` that end in whole data packets at `path`, with
/// their times for MPEG-2 when every picture has an increasing time. Parsed codecs
/// count picture starts in complete objects; other codecs count objects. FFmpeg numbers streams
/// as the file does and hands on no object whose end it has not read, as in a file cut short.
/// `None` where the file is not an ASF file with packets of one size, or a packet is laid out in
/// a way this reading does not follow.
pub(crate) fn held_frames(
    path: &Path,
    container: &str,
    stream: i32,
    codec: Option<PictureCodec>,
) -> Option<Frames> {
    if container != NAME {
        return None;
    }
    let stream = u8::try_from(stream).ok()?;
    let file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    count_pictures(&mut BufReader::new(file), length, stream, codec)
        .ok()
        .flatten()
}

/// The count of [`held_frames`] in a file of `length` bytes.
#[cfg(test)]
fn count<R: Read + Seek>(file: &mut R, length: u64, stream: u8) -> io::Result<Option<u64>> {
    Ok(count_pictures(file, length, stream, None)?.map(|frames| frames.held))
}

fn count_pictures<R: Read + Seek>(
    file: &mut R,
    length: u64,
    stream: u8,
    codec: Option<PictureCodec>,
) -> io::Result<Option<Frames>> {
    let Some(properties) = properties(file)? else {
        return Ok(None);
    };
    let Some(packets) = properties.data_packets(file, length)? else {
        return Ok(None);
    };
    let Ok(size) = usize::try_from(packets.size) else {
        return Ok(None);
    };
    if size > MOST_OBJECT_BYTES {
        return Ok(None);
    }
    let mut pictures = ObjectPictures::new(codec);
    // One packet and one object at a time, with a fixed allocation bound.
    let mut packet = vec![0; size];
    let mut objects = 0;
    let mut started = false;
    file.seek(SeekFrom::Start(packets.first))?;
    for _ in 0..packets.whole {
        file.read_exact(&mut packet)?;
        let Some(in_packet) = visit_objects(
            &packet,
            stream,
            &mut started,
            &mut |number, offset, size, time, data| {
                pictures.fragment(number, offset, size, time, data)
            },
        ) else {
            return Ok(None);
        };
        objects += in_packet;
    }
    Ok(Some(Frames {
        held: if codec.is_some() {
            pictures.count
        } else {
            objects
        },
        read: Some(0),
        codec,
        preroll: properties.preroll,
        times: pictures.times(),
    }))
}

/// The flag of the first byte of a data packet that says error correction data comes first, and
/// the bits of that byte that give its length.
const ERROR_CORRECTION_PRESENT: u8 = 0x80;
const ERROR_CORRECTION_LENGTH: u8 = 0x0f;

/// The flag of the length type flags that says the packet holds several payloads.
const MULTIPLE_PAYLOADS: u8 = 0x01;

/// The bits of the payload flags that give the number of payloads, and the shift to the 2 bits
/// that give the size of each payload's length.
const PAYLOAD_COUNT: u8 = 0x3f;
const PAYLOAD_LENGTH_TYPE: u8 = 6;

/// The stream number of a payload, without the flag of a key frame.
const STREAM_NUMBER: u8 = 0x7f;

/// A replicated data length of 1 marks compressed payloads: whole media objects, each after a
/// byte of its size.
const COMPRESSED: u64 = 1;

/// Reads the fields of a data packet one after the other.
struct Fields<'a> {
    packet: &'a [u8],
    at: usize,
}

impl Fields<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.packet.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    /// A field whose size the lowest 2 bits of `kind` give: none, a byte, a word or a double
    /// word.
    fn sized(&mut self, kind: u8) -> Option<u64> {
        let width = match kind & 0b11 {
            0 => return Some(0),
            1 => 1,
            2 => 2,
            _ => 4,
        };
        let bytes = self.packet.get(self.at..self.at + width)?;
        self.at += width;
        Some(
            bytes
                .iter()
                .rev()
                .fold(0, |value, &byte| (value << 8) | u64::from(byte)),
        )
    }

    fn skip(&mut self, count: u64) -> Option<()> {
        let end = self.at.checked_add(usize::try_from(count).ok()?)?;
        (end <= self.packet.len()).then(|| self.at = end)
    }
}

/// The replicated data of a payload that is not compressed starts with the size of its media
/// object, in 4 bytes.
const OBJECT_SIZE_BYTES: u64 = 4;

/// How many media objects of `stream` end in one data packet, by the Payload Parsing Information
/// and the payload headers of the ASF specification: the payloads whose offset and length reach
/// the size of their object, and each object of a compressed payload. Where the packet holds
/// several payloads, it reads them by the lengths they state, as many as the packet states,
/// whatever packet length and padding it states, so that a payload FFmpeg leaves out counts too.
/// A single payload runs to the packet length less the padding, as FFmpeg reads it. `None` where
/// a field runs past the packet, or a payload states no size of its object.
///
/// `started` says whether an object of `stream` is under way. FFmpeg's reader skips a payload
/// that does not start an object where none is under way (`asf_parse_packet`), so the end of an
/// object whose start the file does not hold, as in a recording that starts in a frame, does
/// not count.
#[cfg(test)]
fn objects_in(packet: &[u8], stream: u8, started: &mut bool) -> Option<u64> {
    visit_objects(packet, stream, started, &mut |_, _, _, _, _| Some(()))
}

fn visit_objects(
    packet: &[u8],
    stream: u8,
    started: &mut bool,
    visit: &mut impl FnMut(u64, u64, u64, Option<u32>, &[u8]) -> Option<()>,
) -> Option<u64> {
    let mut fields = Fields { packet, at: 0 };
    let mut flags = fields.byte()?;
    if flags & ERROR_CORRECTION_PRESENT != 0 {
        fields.skip(u64::from(flags & ERROR_CORRECTION_LENGTH))?;
        flags = fields.byte()?;
    }
    let properties = fields.byte()?;
    let packet_length = fields.sized(flags >> 5)?;
    // The sequence.
    fields.sized(flags >> 1)?;
    let padding = fields.sized(flags >> 3)?;
    // The send time and the duration.
    fields.skip(6)?;
    let (payloads, length_kind) = if flags & MULTIPLE_PAYLOADS == 0 {
        (1, None)
    } else {
        let byte = fields.byte()?;
        (byte & PAYLOAD_COUNT, Some(byte >> PAYLOAD_LENGTH_TYPE))
    };
    let packet_size = u64::try_from(packet.len()).ok()?;
    let mut objects = 0;
    for _ in 0..payloads {
        let number = fields.byte()? & STREAM_NUMBER;
        let object_number = fields.sized(properties >> 4)?;
        let offset = fields.sized(properties >> 2)?;
        let replicated = fields.sized(properties)?;
        let mut time = None;
        let object_size = if replicated == COMPRESSED {
            // The presentation time delta.
            fields.byte()?;
            None
        } else if replicated >= OBJECT_SIZE_BYTES {
            let size = le32(packet, fields.at)?;
            // The presentation time follows the object size in the replicated data. Payload
            // extensions after it can hold another time, which FFmpeg takes instead.
            if replicated == 8 {
                time = le32(packet, fields.at + 4);
            }
            fields.skip(replicated)?;
            Some(u64::from(size))
        } else {
            return None;
        };
        let length = if let Some(kind) = length_kind {
            fields.sized(kind)?
        } else {
            single_length(packet_size, packet_length, padding, fields.at)?
        };
        match object_size {
            Some(size) if number == stream => {
                let end = fields.at.checked_add(usize::try_from(length).ok()?)?;
                visit(
                    object_number,
                    offset,
                    size,
                    time,
                    packet.get(fields.at..end)?,
                )?;
                *started |= offset == 0;
                if *started && offset + length == size {
                    objects += 1;
                    *started = false;
                }
            }
            Some(_) => {}
            None => {
                objects += compressed_objects(&fields, length, &mut |data| {
                    if number == stream {
                        visit(
                            object_number,
                            0,
                            u64::try_from(data.len()).ok()?,
                            None,
                            data,
                        )?;
                    }
                    Some(())
                })? * u64::from(number == stream);
            }
        }
        fields.skip(length)?;
    }
    Some(objects)
}

/// The length of a single payload that starts at byte `at` of a packet of `packet_size` bytes, as
/// FFmpeg reads it: to the packet length the packet states, or its size where it states none,
/// less the padding.
fn single_length(packet_size: u64, packet_length: u64, padding: u64, at: usize) -> Option<u64> {
    let stated = match packet_length {
        0 => packet_size,
        stated => stated.min(packet_size),
    };
    stated
        .checked_sub(padding)?
        .checked_sub(u64::try_from(at).ok()?)
}

/// How many objects the compressed payload of `length` bytes at the place of `fields` holds, each
/// after a byte of its size.
fn compressed_objects(
    fields: &Fields<'_>,
    length: u64,
    visit: &mut impl FnMut(&[u8]) -> Option<()>,
) -> Option<u64> {
    let end = fields.at.checked_add(usize::try_from(length).ok()?)?;
    let mut sub_payloads = Fields {
        packet: fields.packet.get(fields.at..end)?,
        at: 0,
    };
    let mut count = 0;
    while sub_payloads.at < sub_payloads.packet.len() {
        let size = sub_payloads.byte()?;
        let start = sub_payloads.at;
        sub_payloads.skip(u64::from(size))?;
        visit(&sub_payloads.packet[start..sub_payloads.at])?;
        count += 1;
    }
    Some(count)
}

/// The independent picture count and the same count in packets FFmpeg hands on.
pub(crate) struct Frames {
    held: u64,
    read: Option<u64>,
    codec: Option<PictureCodec>,
    preroll: u64,
    times: Option<Vec<u32>>,
}

impl Frames {
    /// The increasing object times give the slots in display order even when a P picture
    /// precedes its B pictures in the file. Using FFmpeg's times adds a period after frame 0.
    /// See `docs/adr/0733-mpeg-2-in-asf-uses-the-times-of-picture-objects.md`.
    pub(crate) fn time(&self, frame: u64) -> Option<i64> {
        let time = self.times.as_ref()?.get(usize::try_from(frame).ok()?)?;
        Some(i64::from(*time) - i64::try_from(self.preroll).ok()?)
    }

    pub(crate) fn packet(&mut self, data: &[u8]) {
        self.read = self.read.and_then(|read| {
            read.checked_add(self.codec.map_or(Some(1), |codec| codec.pictures(data))?)
        });
    }

    pub(crate) fn missing(&self, packets: u64) -> Option<(u64, u64)> {
        let read = if self.codec.is_some() {
            self.read?
        } else {
            packets
        };
        (read < self.held).then_some((self.held, read))
    }
}

/// Codecs for which an ASF media object need not contain a picture.
#[derive(Clone, Copy)]
pub(crate) enum PictureCodec {
    H264,
    Hevc,
    Mpeg4,
    Mpeg2,
}

/// Bound the packet, the object and the table of times to this many bytes each.
/// Larger objects keep the documented no-count fallback. Why:
/// `docs/adr/0243-count-coded-pictures-in-asf-media-objects.md`.
const MOST_OBJECT_BYTES: usize = 16 * 1024 * 1024;

struct ObjectPictures {
    codec: Option<PictureCodec>,
    number: Option<u64>,
    size: u64,
    data: Vec<u8>,
    count: u64,
    /// The presentation time of the first fragment of the current object.
    time: Option<u32>,
    /// One millisecond timestamp per complete MPEG-2 picture, or none for the whole stream.
    times: Option<Vec<u32>>,
    /// Whether FFmpeg shows every MPEG-2 picture so far in the order of the file.
    shown_in_file_order: bool,
}

impl ObjectPictures {
    fn new(codec: Option<PictureCodec>) -> Self {
        Self {
            codec,
            number: None,
            size: 0,
            data: Vec::new(),
            count: 0,
            time: None,
            times: matches!(codec, Some(PictureCodec::Mpeg2)).then(Vec::new),
            shown_in_file_order: true,
        }
    }

    fn fragment(
        &mut self,
        number: u64,
        offset: u64,
        size: u64,
        time: Option<u32>,
        data: &[u8],
    ) -> Option<()> {
        let Some(codec) = self.codec else {
            return Some(());
        };
        let size_usize = usize::try_from(size).ok()?;
        if size_usize > MOST_OBJECT_BYTES {
            return None;
        }
        if offset == 0 {
            self.number = Some(number);
            self.time = time;
            self.size = size;
            self.data.clear();
        }
        // A recording may start inside an object, whose missing beginning cannot be counted.
        let Some(started) = self.number else {
            return Some(());
        };
        if started != number
            || self.size != size
            || offset != u64::try_from(self.data.len()).ok()?
        {
            return None;
        }
        let end = self.data.len().checked_add(data.len())?;
        if end > size_usize {
            return None;
        }
        self.data.extend_from_slice(data);
        if end == size_usize {
            if codec.pictures(&self.data)? == 1 {
                self.record_time();
                self.count = self.count.checked_add(1)?;
            }
            self.number = None;
            self.data.clear();
        }
        Some(())
    }

    /// A missing time must not shift all later pictures, and a frame stored as two pictures would
    /// take two times. Bound the table independently of the file length and keep counting pictures
    /// even without the table.
    fn record_time(&mut self) {
        let field = self.times.is_some() && holds_a_field_picture(&self.data);
        if self.times.is_some() && self.shown_in_file_order {
            self.shown_in_file_order = self.keeps_the_file_order();
        }
        let Some(times) = &mut self.times else {
            return;
        };
        if let Some(time) = self.time
            && !field
            && times.last().is_none_or(|&last| last < time)
            && times.len() < MOST_OBJECT_BYTES / size_of::<u32>()
        {
            times.push(time);
        } else {
            self.times = None;
        }
    }

    /// The table, where the nth time belongs to the nth frame shown. B pictures are shown in another
    /// order than the file holds them, and the pictures at the start of a cut can be left out, so
    /// the order of the file only places an uneven step in a stream that has neither.
    /// See `docs/adr/0733-mpeg-2-in-asf-uses-the-times-of-picture-objects.md`.
    fn times(self) -> Option<Vec<u32>> {
        self.times
            .filter(|times| self.shown_in_file_order || steps_are_even(times))
    }

    /// Whether the complete object holds an MPEG-2 picture that keeps the frames in the order of the
    /// file: an I picture after a sequence header first, then I and P pictures.
    fn keeps_the_file_order(&self) -> bool {
        // `picture_coding_type`, after the 10 bits of `temporal_reference`.
        let coding_type = units(&self.data, split_at_start_codes)
            .find(|unit| unit.first() == Some(&0x00))
            .and_then(|unit| Some(unit.get(2)? >> 3 & 0b111));
        match self.count {
            0 => coding_type == Some(1) && holds_a_sequence_header(&self.data),
            _ => matches!(coding_type, Some(1 | 2)),
        }
    }
}

/// Whether the picture of an object is one field of a frame: the `picture_structure` of its picture
/// coding extension, whose identifier is 8, names no whole frame (3).
fn holds_a_field_picture(data: &[u8]) -> bool {
    units(data, split_at_start_codes).any(|unit| {
        matches!(*unit, [0xb5, identifier, _, structure, ..]
            if identifier >> 4 == 8 && structure & 0b11 != 3)
    })
}

/// Whether increasing times in whole milliseconds step by one frame period, which rounding
/// lengthens or shortens by at most 1 ms.
fn steps_are_even(times: &[u32]) -> bool {
    let steps = times.windows(2).map(|pair| pair[1] - pair[0]);
    let (shortest, longest) = (steps.clone().min(), steps.max());
    longest
        .zip(shortest)
        .is_none_or(|(longest, shortest)| longest - shortest <= 1)
}

impl PictureCodec {
    /// Count a picture start, not each slice. Objects with more than one first slice are outside
    /// this count: those starts can be separate pictures or redundant representations of one.
    fn pictures(self, data: &[u8]) -> Option<u64> {
        let mut pictures = 0;
        for unit in units(data, split_at_start_codes) {
            let &header = unit.first()?;
            let starts = match self {
                Self::H264 => match header & 0x1f {
                    1 | 5 => Bits::new(unit.get(1..)?).unsigned()? == 0,
                    // Partitioned, auxiliary and extension slices need another reading.
                    2..=4 | 19..=21 => return None,
                    _ => false,
                },
                Self::Hevc => {
                    let &second = unit.get(1)?;
                    // Only the base layer; another layer can repeat the same picture.
                    if header & 1 != 0 || second & 0xf8 != 0 {
                        return None;
                    }
                    header >> 1 & 0x3f <= 31 && unit.get(2)? & 0x80 != 0
                }
                Self::Mpeg4 => header == 0xb6,
                Self::Mpeg2 => header == 0x00,
            };
            pictures += u64::from(starts);
        }
        (pictures <= 1).then_some(pictures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A packet of `size` bytes with several payloads: flags with a word of packet length and a
    /// word of padding, properties with a byte of object number, a double word of offset and a
    /// byte of replicated data length, then `payloads` as (stream, offset, data length, object
    /// size).
    fn packet(size: usize, payloads: &[(u8, u32, u16, u32)]) -> Vec<u8> {
        let mut bytes = vec![0x51, 0x5d, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        bytes.push(0x80 | u8::try_from(payloads.len()).unwrap());
        for (object, &(stream, offset, length, object_size)) in payloads.iter().enumerate() {
            bytes.push(stream);
            bytes.push(u8::try_from(object).unwrap());
            bytes.extend(offset.to_le_bytes());
            bytes.push(8);
            bytes.extend(object_size.to_le_bytes());
            bytes.extend([0; 4]);
            bytes.extend(length.to_le_bytes());
            bytes.extend(std::iter::repeat_n(0, usize::from(length)));
        }
        bytes.resize(size, 0);
        bytes
    }

    /// The start codes of a sequence header and of an I picture, with the picture's coding type.
    const OPENING: [u8; 10] = [0, 0, 1, 0xb3, 0, 0, 1, 0, 0, 1 << 3];

    #[test]
    fn only_the_first_fragment_times_a_picture() {
        let mut pictures = ObjectPictures::new(Some(PictureCodec::Mpeg2));
        pictures
            .fragment(1, 0, 10, Some(3180), &OPENING[..3])
            .unwrap();
        pictures.fragment(1, 3, 10, None, &OPENING[3..]).unwrap();
        assert_eq!(pictures.times, Some(vec![3180]));
    }

    #[test]
    fn a_missing_or_non_increasing_time_leaves_the_picture_count_intact() {
        for second in [None, Some(3100), Some(3099)] {
            let mut pictures = ObjectPictures::new(Some(PictureCodec::Mpeg2));
            for (number, time) in [(1, Some(3100)), (2, second), (3, Some(3180))] {
                pictures.fragment(number, 0, 10, time, &OPENING).unwrap();
            }
            assert_eq!(pictures.count, 3);
            assert_eq!(pictures.times, None);
        }
    }

    #[test]
    fn fields_stored_as_pictures_of_their_own_leave_the_frames_without_times() {
        for (structure, times) in [(1, None), (2, None), (3, Some(vec![0, 20]))] {
            let picture = [&OPENING[..], &[0, 0, 1, 0xb5, 0x8f, 0xff, 0xf0 | structure]].concat();
            let size = u64::try_from(picture.len()).unwrap();
            let mut pictures = ObjectPictures::new(Some(PictureCodec::Mpeg2));
            for (number, time) in [(1, 0), (2, 20)] {
                pictures
                    .fragment(number, 0, size, Some(time), &picture)
                    .unwrap();
            }
            assert_eq!(pictures.count, 2);
            assert_eq!(pictures.times(), times);
        }
    }

    #[test]
    fn uneven_times_are_kept_only_where_the_frames_are_shown_in_the_order_of_the_file() {
        const P: [u8; 6] = [0, 0, 1, 0, 0, 2 << 3];
        const B: [u8; 6] = [0, 0, 1, 0, 0, 3 << 3];
        const EVEN: [u32; 4] = [0, 33, 67, 100];
        const UNEVEN: [u32; 4] = [0, 33, 100, 133];
        for (objects, times, kept) in [
            ([&OPENING[..], &P, &P, &P], UNEVEN, true),
            ([&OPENING[..], &P, &B, &P], UNEVEN, false),
            ([&P[..], &OPENING, &P, &P], UNEVEN, false),
            ([&OPENING[..], &P, &B, &P], EVEN, true),
            ([&OPENING[..], &B, &B, &P], EVEN, true),
        ] {
            let mut pictures = ObjectPictures::new(Some(PictureCodec::Mpeg2));
            for (data, time) in objects.into_iter().zip(times) {
                let size = u64::try_from(data.len()).unwrap();
                pictures.fragment(1, 0, size, Some(time), data).unwrap();
            }
            assert_eq!(pictures.count, 4);
            assert_eq!(pictures.times(), kept.then(|| times.to_vec()));
        }
    }

    #[test]
    fn every_payload_of_the_stream_that_ends_an_object_counts() {
        let payloads = [
            (1, 0, 10, 10),
            (0x81, 0, 5, 5),
            (2, 0, 5, 5),
            (1, 0, 4, 10),
            (1, 4, 6, 10),
            (1, 0, 4, 9),
        ];
        let bytes = packet(200, &payloads);
        let mut started = false;
        assert_eq!(objects_in(&bytes, 1, &mut started), Some(3));
        assert!(started);
        assert_eq!(objects_in(&bytes, 2, &mut false), Some(1));
    }

    #[test]
    fn the_end_of_an_object_counts_only_after_its_start() {
        let bytes = packet(200, &[(1, 7, 3, 10)]);
        assert_eq!(objects_in(&bytes, 1, &mut false), Some(0));
        let mut started = true;
        assert_eq!(objects_in(&bytes, 1, &mut started), Some(1));
        assert!(!started);
    }

    #[test]
    fn compressed_payloads_count_each_object() {
        // Several payloads with a byte of payload length each, and a byte each of object number,
        // offset and replicated data length.
        let mut bytes = vec![0x01, 0x15, 0, 0, 0, 0, 0, 0, 0x41];
        // Stream 1, object 0, a presentation time of 0, compressed, a time delta of 0.
        bytes.extend([1, 0, 0, 1, 0]);
        // 7 bytes of two objects, of 2 and 3 bytes, each after its size.
        bytes.extend([7, 2, 0xaa, 0xbb, 3, 1, 2, 3]);
        assert_eq!(objects_in(&bytes, 1, &mut false), Some(2));
    }

    /// A packet of 100 bytes with a single payload of `stream` at `offset`, and `padding`: flags
    /// with a word of packet length, 0, and of padding, properties with a byte of object number,
    /// a double word of offset and a byte of replicated data length, and `replicated`.
    fn single(stream: u8, offset: u32, padding: u16, replicated: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0x50, 0x5d, 0, 0];
        bytes.extend(padding.to_le_bytes());
        bytes.extend([0; 6]);
        bytes.extend([stream, 0]);
        bytes.extend(offset.to_le_bytes());
        bytes.push(u8::try_from(replicated.len()).unwrap());
        bytes.extend(replicated);
        bytes
    }

    #[test]
    fn a_single_payload_runs_to_the_padding() {
        // 23 bytes of headers with 4 of object size, so the payload holds 77 bytes, or 67 before
        // padding of 10.
        let ends = |stream, offset, padding, object_size: u32| {
            let mut bytes = single(stream, offset, padding, &object_size.to_le_bytes());
            bytes.resize(100, 0);
            objects_in(&bytes, 1, &mut true)
        };
        assert_eq!(ends(1, 0, 0, 77), Some(1));
        assert_eq!(ends(1, 0, 0, 100), Some(0));
        assert_eq!(ends(1, 23, 0, 100), Some(1));
        assert_eq!(ends(2, 0, 0, 77), Some(0));
        assert_eq!(ends(1, 0, 10, 77), Some(0));
        assert_eq!(ends(1, 0, 10, 67), Some(1));
    }

    #[test]
    fn a_single_compressed_payload_counts_each_object_before_the_padding() {
        // 20 bytes of headers and a time delta, two objects of 2 and 3 bytes, then padding.
        let mut bytes = single(1, 0, 73, &[]);
        bytes.pop();
        bytes.extend([1, 0, 2, 0xaa, 0xbb, 3, 1, 2, 3]);
        bytes.resize(100, 0xff);
        assert_eq!(objects_in(&bytes, 1, &mut false), Some(2));
    }

    #[test]
    fn a_payload_without_the_size_of_its_object_gives_no_count() {
        let mut bytes = single(1, 0, 0, &[0, 0]);
        bytes.resize(100, 0);
        assert_eq!(objects_in(&bytes, 1, &mut false), None);
    }

    /// A header object with a File Properties Object of 3 packets of 100 bytes and `flags`, then
    /// a Data Object of `data_size` bytes and `held` packets.
    fn file(flags: u32, data_size: u64, held: usize) -> Vec<u8> {
        let mut properties = FILE_PROPERTIES.to_vec();
        properties.extend(104u64.to_le_bytes());
        properties.resize(56, 0);
        properties.extend(3u64.to_le_bytes());
        properties.resize(88, 0);
        properties.extend(flags.to_le_bytes());
        properties.extend(100u32.to_le_bytes());
        properties.extend(100u32.to_le_bytes());
        properties.resize(104, 0);
        let mut file = HEADER.to_vec();
        file.extend(134u64.to_le_bytes());
        file.extend([1, 0, 0, 0, 1, 2]);
        file.extend(properties);
        file.extend(DATA);
        file.extend(data_size.to_le_bytes());
        file.resize(file.len() + 26 + held * 100, 0);
        file
    }

    #[test]
    fn the_packets_run_to_the_end_of_the_file_where_ffmpeg_reads_no_data_size() {
        let whole = |flags, data_size| {
            let mut file = io::Cursor::new(file(flags, data_size, 3));
            let length = file.get_ref().len() as u64;
            let properties = properties(&mut file).unwrap().unwrap();
            properties
                .data_packets(&mut file, length)
                .unwrap()
                .map(|packets| packets.whole)
        };
        assert_eq!(whole(2, 50 + 200), Some(2));
        // Written to a pipe, unknown, or written as it was sent.
        assert_eq!(whole(2, 50), Some(3));
        assert_eq!(whole(2, u64::MAX), Some(3));
        assert_eq!(whole(1, 50 + 200), Some(3));
    }

    #[test]
    fn an_object_cut_off_with_the_file_does_not_count() {
        // Objects of 154 bytes, each in two packets of 77 bytes of payload, the first starting in
        // the first packet or, with `skip`, in the second.
        let counted_from = |flags, data_size, held, skip: usize| {
            let mut bytes = file(flags, data_size, held);
            let first = bytes.len() - held * 100;
            for (index, packet) in bytes[first..]
                .as_chunks_mut::<100>()
                .0
                .iter_mut()
                .enumerate()
            {
                let offset = if (index + skip).is_multiple_of(2) {
                    0
                } else {
                    77
                };
                let header = single(1, offset, 0, &154u32.to_le_bytes());
                packet[..header.len()].copy_from_slice(&header);
            }
            let length = bytes.len() as u64;
            count(&mut io::Cursor::new(bytes), length, 1).unwrap()
        };
        let counted = |flags, data_size, held| counted_from(flags, data_size, held, 0);
        assert_eq!(counted(2, 50 + 300, 3), Some(1));
        assert_eq!(counted(2, 50 + 400, 4), Some(2));
        // Written to a pipe and cut, or written as it was sent and cut.
        assert_eq!(counted(2, 50, 3), Some(1));
        assert_eq!(counted(1, 50 + 300, 1), Some(0));
        // Started in an object, whose end is left out as FFmpeg leaves it out.
        assert_eq!(counted_from(1, 50, 3, 1), Some(1));
    }

    #[test]
    fn a_payload_that_runs_past_the_packet_gives_no_count() {
        let mut bytes = packet(60, &[(1, 0, 10, 10)]);
        bytes.truncate(30);
        assert_eq!(objects_in(&bytes, 1, &mut false), None);
    }
}
