//! What the header of an MXF file says about its pictures: whether the samples are Y'CbCr or
//! R'G'B', the range of R'G'B', and whether each field is a picture of its own, none of which FFmpeg
//! takes over for JPEG 2000, and whether they are coded as AVC-Intra, which FFmpeg reports as any
//! other H.264. It also says how many pictures there are in a second. Why:
//! `docs/adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md`,
//! `docs/adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md`,
//! `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md` and
//! `docs/adr/0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md`.
//!
//! The header metadata is a run of sets, one MXF item each. A picture essence descriptor is a set
//! whose items each have a tag of 2 bytes and a length of 2 bytes (SMPTE ST 377-1, 9.3 and Annex
//! F). One of the two kinds describes Y'CbCr (CDCI), the other R'G'B' (RGBA).

use std::io::{self, Read, Seek};

use seizurecheck_core::colour::Range;

use super::{BerLength, KEY_LENGTH, KEY_START, PARTITION, ber_length, header_partition};
use crate::file_bytes::bytes_at;
use crate::info::Rational;

/// What the picture descriptors say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Described {
    /// `None` when a descriptor is of a kind not read here, two differ, as seizurecheck does not
    /// follow which track each belongs to, or the header says that it is not final.
    pub(crate) samples: Option<Samples>,
    /// Whether one says that each field is a picture of its own.
    pub(crate) fields_apart: bool,
    /// Whether every one says that its pictures are coded as a class of AVC-Intra.
    pub(crate) avc_intra: bool,
    /// The stored pictures in a second, each a field or a frame. `None` when a descriptor states none,
    /// two differ or the header says that it is not final.
    pub(crate) rate: Option<Rational>,
}

/// What the samples of a picture track are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Samples {
    /// Y', Cb and Cr.
    YCbCr,
    /// R', G' and B', in this range where the reference levels show one.
    Rgb {
        range: Option<Range>,
        /// Whether these are the components of the picture, in this order.
        in_order: bool,
    },
}

/// The first bytes of the key of a set whose items have tags and lengths of 2 bytes, but for the
/// version of the register in byte 7.
const SET: [u8; 7] = [6, 14, 43, 52, 2, 0x53, 1];
/// Bytes 8 to 13 of the key of a set of the header metadata.
const STRUCTURAL_METADATA: [u8; 6] = [13, 1, 1, 1, 1, 1];
/// Byte 14 of the key of each descriptor of a picture track: the generic one, CDCI, RGBA and that
/// of MPEG video, which is a kind of CDCI.
const GENERIC: u8 = 0x27;
const CDCI: u8 = 0x28;
const RGBA: u8 = 0x29;
const MPEG_VIDEO: u8 = 0x51;

/// The sample rate, which for pictures is the number of stored fields or frames in a second (SMPTE ST
/// 377-1:2019, G.2.2).
const SAMPLE_RATE: u16 = 0x3001;
/// The label of the way the pictures are put into the file.
const ESSENCE_CONTAINER: u16 = 0x3004;
/// Its first bytes for JPEG 2000 (SMPTE ST 422), but for the version of the register in byte 7. Byte
/// 14 is then 3 or 5 where each item holds one field.
const JPEG_2000_CONTAINER: [u8; 7] = [6, 14, 43, 52, 4, 1, 1];
const JPEG_2000_WRAPPING: [u8; 6] = [13, 1, 3, 1, 2, 12];
/// The label of the way the pictures are coded.
const PICTURE_CODING: u16 = 0x3201;
/// Its first bytes for the H.264 intra profiles, but for the version of the register in byte 7.
/// Byte 14 is then the profile, or the class of AVC-Intra of 50, 100 or 200 Mbit/s that SMPTE
/// RP 2027 fixes, and byte 15 the raster.
const H264_INTRA_CODING: [u8; 7] = [6, 14, 43, 52, 4, 1, 1];
const H264_INTRA: [u8; 6] = [4, 1, 2, 2, 1, 0x32];
const AVC_INTRA_CLASSES: [u8; 3] = [0x21, 0x31, 0x32];
/// How the lines of a frame are stored: 1 is two fields apart, and 2 is one field alone.
const FRAME_LAYOUT: u16 = 0x320c;
/// The components in their order with the bits of each, in an RGBA descriptor.
const PIXEL_LAYOUT: u16 = 0x3401;
/// The levels of white and of black, in an RGBA descriptor.
const HIGHEST_REFERENCE_LEVEL: u16 = 0x3406;
const LOWEST_REFERENCE_LEVEL: u16 = 0x3407;

/// The most bytes a set of items with lengths of 2 bytes holds here. FFmpeg's reader accepts more,
/// and a descriptor is far shorter.
const MOST_BYTES_OF_A_SET: u64 = 65_536;
/// The most items looked at before the first picture. A header holds some hundred.
const MOST_ITEMS: usize = 65_536;

/// What the picture descriptors in the header of an MXF file say, `None` when it holds none.
pub(crate) fn described<R: Read + Seek>(
    file: &mut R,
    length: u64,
) -> io::Result<Option<Described>> {
    let Some(mut at) = header_partition(file)? else {
        return Ok(None);
    };
    let mut described: Option<Described> = None;
    let mut closed = None;
    for _ in 0..MOST_ITEMS {
        let Some(item) = item(file, length, at)? else {
            break;
        };
        // Byte 14 of the key of a partition pack: 2 and 4 are closed, so its metadata is final.
        if closed.is_none() {
            closed = Some(matches!(item.key[14], 2 | 4));
        } else if !item.is_header_metadata() {
            break;
        }
        if let Some(kind) = item.picture_descriptor() {
            let size = usize::try_from(item.size.min(MOST_BYTES_OF_A_SET)).unwrap_or(usize::MAX);
            let set = bytes_at(file, item.data, size)?;
            let samples = match kind {
                CDCI | MPEG_VIDEO => Some(Samples::YCbCr),
                RGBA => rgb(&set),
                _ => None,
            };
            let rate = rate(&set);
            let before = described.unwrap_or(Described {
                samples,
                fields_apart: false,
                avc_intra: true,
                rate,
            });
            described = Some(Described {
                samples: samples.filter(|_| before.samples == samples && closed == Some(true)),
                fields_apart: before.fields_apart || fields_apart(&set),
                avc_intra: before.avc_intra && is_avc_intra(&set),
                rate: rate.filter(|_| before.rate == rate && closed == Some(true)),
            });
        }
        at = item.data + item.size;
    }
    Ok(described)
}

/// Whether a descriptor says that each field is a picture of its own.
fn fields_apart(set: &[u8]) -> bool {
    let by_label = value(set, ESSENCE_CONTAINER).is_some_and(|label| {
        label.len() == 16
            && label[..7] == JPEG_2000_CONTAINER
            && label[8..14] == JPEG_2000_WRAPPING
            && matches!(label[14], 3 | 5)
    });
    by_label || matches!(value(set, FRAME_LAYOUT), Some([1 | 2]))
}

/// Whether a descriptor says that its pictures are coded as a class of AVC-Intra.
fn is_avc_intra(set: &[u8]) -> bool {
    value(set, PICTURE_CODING).is_some_and(|label| {
        label.len() == 16
            && label[..7] == H264_INTRA_CODING
            && label[8..14] == H264_INTRA
            && AVC_INTRA_CLASSES.contains(&label[14])
    })
}

/// An MXF item: its key, and where its data starts and how long it is.
struct Item {
    key: [u8; 16],
    data: u64,
    size: u64,
}

impl Item {
    /// Whether the item can stand between the header partition pack and the pictures: anything but
    /// the pack of another partition and an item of the pictures or the sound.
    fn is_header_metadata(&self) -> bool {
        const ESSENCE: [u8; 2] = [1, 2];
        let another_partition = self.key[..13] == PARTITION && (2..=4).contains(&self.key[13]);
        !another_partition && self.key[4..6] != ESSENCE
    }

    fn picture_descriptor(&self) -> Option<u8> {
        let kind = self.key[14];
        (self.key[..7] == SET
            && self.key[8..14] == STRUCTURAL_METADATA
            && matches!(kind, GENERIC | CDCI | RGBA | MPEG_VIDEO))
        .then_some(kind)
    }
}

/// The whole item at `at`, `None` where the file holds none.
fn item<R: Read + Seek>(file: &mut R, length: u64, at: u64) -> io::Result<Option<Item>> {
    let header = bytes_at(file, at, 25)?;
    let Some(key) = header
        .first_chunk::<16>()
        .filter(|key| key.starts_with(&KEY_START))
    else {
        return Ok(None);
    };
    let BerLength::Read { value, size } = ber_length(&header[16..]) else {
        return Ok(None);
    };
    let data = at + KEY_LENGTH + size as u64;
    Ok((value <= length.saturating_sub(data)).then_some(Item {
        key: *key,
        data,
        size: value,
    }))
}

/// The data of the first item of a set with this tag.
fn value(mut set: &[u8], wanted: u16) -> Option<&[u8]> {
    while let Some((&[tag_high, tag_low, size_high, size_low], rest)) = set.split_first_chunk() {
        let size = usize::from(u16::from_be_bytes([size_high, size_low]));
        let data = rest.get(..size)?;
        if u16::from_be_bytes([tag_high, tag_low]) == wanted {
            return Some(data);
        }
        set = &rest[size..];
    }
    None
}

/// The number of 4 bytes with this tag.
fn number(set: &[u8], tag: u16) -> Option<u32> {
    Some(u32::from_be_bytes(value(set, tag)?.try_into().ok()?))
}

/// The sample rate a descriptor states, a fraction of two signed numbers.
fn rate(set: &[u8]) -> Option<Rational> {
    let (numerator, denominator) = value(set, SAMPLE_RATE)?.split_first_chunk()?;
    let denominator = denominator.try_into().ok()?;
    Rational::new((
        i32::from_be_bytes(*numerator),
        i32::from_be_bytes(denominator),
    ))
}

/// What an RGBA descriptor says, `None` where its pixel layout names other components than R, G
/// and B, as that of a digital cinema package does, whose pictures are X'Y'Z', or an opacity. A
/// layout without a name, as asdcplib wrote it up to version 2.13.0, stands for R, G and B.
fn rgb(set: &[u8]) -> Option<Samples> {
    let levels = number(set, LOWEST_REFERENCE_LEVEL).zip(number(set, HIGHEST_REFERENCE_LEVEL));
    let range_of = |bits| levels.and_then(|(black, white)| range(bits, black, white));
    let mut bits = [None; 3];
    let mut names = Vec::new();
    for &[component, depth] in value(set, PIXEL_LAYOUT)?.as_chunks::<2>().0 {
        // The end of the layout.
        if component == 0 {
            break;
        }
        names.push(component);
        let component = match component {
            // Bits that hold nothing.
            b'F' => continue,
            b'R' => 0,
            b'G' => 1,
            b'B' => 2,
            _ => return None,
        };
        bits[component] = Some(u32::from(depth));
    }
    if names.is_empty() {
        // The levels of each depth are different ones.
        return Some(Samples::Rgb {
            range: (8..=16).find_map(range_of),
            in_order: true,
        });
    }
    let [Some(red), Some(green), Some(blue)] = bits else {
        return None;
    };
    let range = (red == green && green == blue)
        .then(|| range_of(red))
        .flatten();
    // Filler after the components pads a pixel to whole bytes, as bmx writes it. A code stream has
    // none.
    while names.last() == Some(&b'F') {
        names.pop();
    }
    Some(Samples::Rgb {
        range,
        in_order: names == b"RGB",
    })
}

/// The range with these levels of black and white at a depth: from the lowest number to the
/// highest, or from 16 to 235 of 8 bits (Rec. ITU-R BT.709-6, 5.6, BT.2100-3, Table 9). `None` for
/// other levels.
fn range(bits: u32, black: u32, white: u32) -> Option<Range> {
    if !(8..=16).contains(&bits) {
        return None;
    }
    let step = bits - 8;
    if (black, white) == (0, (1 << bits) - 1) {
        Some(Range::Full)
    } else if (black, white) == (16 << step, 235 << step) {
        Some(Range::Narrow)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn key(bytes: &[u8]) -> [u8; 16] {
        let mut key = [0; 16];
        key[..bytes.len()].copy_from_slice(bytes);
        key
    }

    fn item_of(key: [u8; 16], data: &[u8]) -> Vec<u8> {
        let mut bytes = key.to_vec();
        bytes.push(0x83);
        bytes.extend(&u32::try_from(data.len()).unwrap().to_be_bytes()[1..]);
        bytes.extend(data);
        bytes
    }

    fn pack(kind: u8) -> Vec<u8> {
        let mut pack = key(&PARTITION);
        pack[13] = kind;
        pack[14] = 4;
        item_of(pack, &[0; 88])
    }

    fn descriptor(kind: u8, items: &[(u16, &[u8])]) -> Vec<u8> {
        let mut data = Vec::new();
        for (tag, value) in items {
            data.extend(tag.to_be_bytes());
            data.extend(u16::try_from(value.len()).unwrap().to_be_bytes());
            data.extend(*value);
        }
        let mut set = key(&SET);
        set[7] = 1;
        set[8..14].copy_from_slice(&STRUCTURAL_METADATA);
        set[14] = kind;
        item_of(set, &data)
    }

    fn fill() -> Vec<u8> {
        item_of(key(&[6, 14, 43, 52, 1, 1, 1, 2, 3, 1, 2, 16, 1]), &[0; 7])
    }

    fn picture() -> Vec<u8> {
        item_of(
            key(&[6, 14, 43, 52, 1, 2, 1, 1, 13, 1, 3, 1, 21, 1, 8, 1]),
            &[1],
        )
    }

    fn read_all(parts: &[Vec<u8>]) -> Option<Described> {
        let bytes = parts.concat();
        described(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap()
    }

    fn read(parts: &[Vec<u8>]) -> Option<Samples> {
        read_all(parts).and_then(|described| described.samples)
    }

    fn cdci() -> Vec<u8> {
        descriptor(CDCI, &[(0x3301, &[0, 0, 0, 12])])
    }

    fn rgba(layout: &[u8], black: u32, white: u32) -> Vec<u8> {
        descriptor(
            RGBA,
            &[
                (0x3203, &[0; 4]),
                (PIXEL_LAYOUT, layout),
                (HIGHEST_REFERENCE_LEVEL, &white.to_be_bytes()),
                (LOWEST_REFERENCE_LEVEL, &black.to_be_bytes()),
            ],
        )
    }

    #[test]
    fn the_descriptor_in_the_header_says_what_the_samples_are() {
        let ycbcr = Some(Samples::YCbCr);
        for parts in [
            vec![pack(2), fill(), cdci(), fill()],
            vec![
                vec![0; 300],
                pack(2),
                cdci(),
                picture(),
                rgba(b"R\x08", 0, 1),
            ],
            vec![pack(2), descriptor(CDCI, &[])],
            vec![pack(2), descriptor(MPEG_VIDEO, &[])],
            vec![pack(2), cdci(), descriptor(CDCI, &[])],
        ] {
            assert_eq!(read(&parts), ycbcr, "{parts:?}");
        }
    }

    #[test]
    fn descriptors_that_do_not_say_it_give_nothing() {
        for parts in [
            vec![vec![0; 40]],
            vec![pack(2)],
            vec![pack(2), picture(), cdci()],
            vec![pack(2), pack(4), cdci()],
        ] {
            assert_eq!(read_all(&parts), None, "{parts:?}");
        }
        let rgb = || rgba(b"R\x0cG\x0cB\x0c\0\0", 0, 4095);
        for parts in [
            vec![pack(2), descriptor(GENERIC, &[])],
            vec![pack(2), cdci(), descriptor(GENERIC, &[])],
            vec![pack(2), descriptor(GENERIC, &[]), cdci()],
            vec![pack(2), cdci(), rgb()],
            vec![pack(2), cdci(), rgb(), cdci()],
            // X'Y'Z', an opacity, a missing component and no layout.
            vec![pack(2), rgba(b"\xd8\x0c\xd9\x0c\xda\x0c\0\0", 0, 4095)],
            vec![pack(2), rgba(b"R\x0cG\x0cB\x0cA\x0c\0\0", 0, 4095)],
            vec![pack(2), rgba(b"R\x0cG\x0c\0\0B\x0c", 0, 4095)],
            vec![pack(2), descriptor(RGBA, &[])],
        ] {
            assert!(read_all(&parts).is_some(), "{parts:?}");
            assert_eq!(read(&parts), None, "{parts:?}");
        }
        // The file ends inside the descriptor.
        let mut cut = [pack(2), cdci()].concat();
        cut.pop();
        assert_eq!(read(&[cut]), None);
    }

    #[test]
    fn only_a_closed_header_says_what_the_samples_are() {
        for (status, samples) in [
            (1, None),
            (2, Some(Samples::YCbCr)),
            (3, None),
            (4, Some(Samples::YCbCr)),
        ] {
            let mut header = pack(2);
            header[14] = status;
            assert_eq!(read(&[header, cdci()]), samples, "{status}");
        }
    }

    #[test]
    fn a_field_in_each_picture_is_found_by_the_label_or_the_layout() {
        let label = |wrapping| {
            let mut label = [6, 14, 43, 52, 4, 1, 1, 7, 13, 1, 3, 1, 2, 12, 0, 0];
            label[14] = wrapping;
            label
        };
        let apart = |items: &[(u16, &[u8])]| {
            // Any descriptor that says so counts, also in a header that is not final.
            let mut header = pack(2);
            header[14] = 1;
            let set = descriptor(CDCI, items);
            let one = read_all(&[pack(2), set.clone()]).unwrap().fields_apart;
            let two = read_all(&[header, cdci(), set, cdci()])
                .unwrap()
                .fields_apart;
            assert_eq!(one, two);
            one
        };
        // A frame, a clip, one field, both fields, one field at twice the rate, a frame.
        for (wrapping, expected) in [
            (1, false),
            (2, false),
            (3, true),
            (4, false),
            (5, true),
            (6, false),
        ] {
            assert_eq!(
                apart(&[(ESSENCE_CONTAINER, &label(wrapping))]),
                expected,
                "{wrapping}"
            );
        }
        // The same byte in the label of another codec.
        let mut other = label(3);
        other[13] = 10;
        assert!(!apart(&[(ESSENCE_CONTAINER, &other)]));
        assert!(!apart(&[(ESSENCE_CONTAINER, &label(3)[..15])]));
        // A whole frame, fields apart, one field, mixed fields, a segmented frame.
        for (layout, expected) in [(0, false), (1, true), (2, true), (3, false), (4, false)] {
            assert_eq!(apart(&[(FRAME_LAYOUT, &[layout])]), expected, "{layout}");
        }
    }

    #[test]
    fn only_the_label_of_a_class_of_avc_intra_tells_avc_intra() {
        let label = |profile| {
            let mut label = [6, 14, 43, 52, 4, 1, 1, 10, 4, 1, 2, 2, 1, 0x32, 0, 1];
            label[14] = profile;
            label
        };
        let coded = |label: &[u8]| descriptor(CDCI, &[(PICTURE_CODING, label)]);
        let read = |parts: &[Vec<u8>]| read_all(parts).unwrap().avc_intra;
        // High 10 Intra, class 50, High 4:2:2 Intra, class 100, class 200, High 4:4:4 Intra.
        for (profile, expected) in [
            (0x20, false),
            (0x21, true),
            (0x30, false),
            (0x31, true),
            (0x32, true),
            (0x40, false),
        ] {
            assert_eq!(
                read(&[pack(2), coded(&label(profile))]),
                expected,
                "{profile:#x}"
            );
        }
        let class_50 = coded(&label(0x21));
        assert!(read(&[pack(2), class_50.clone(), coded(&label(0x31))]));
        // Another descriptor without the label, a label of another codec and one cut short.
        assert!(!read(&[pack(2), class_50.clone(), cdci()]));
        assert!(!read(&[pack(2), cdci(), class_50]));
        let mut other = label(0x21);
        other[13] = 0x31;
        assert!(!read(&[pack(2), coded(&other)]));
        assert!(!read(&[pack(2), coded(&label(0x21)[..15])]));
    }

    #[test]
    fn the_descriptors_state_the_frame_rate_only_where_they_agree() {
        let rate = |numerator: i32, denominator: i32| {
            let mut bytes = numerator.to_be_bytes().to_vec();
            bytes.extend(denominator.to_be_bytes());
            bytes
        };
        let at = |bytes: &[u8]| descriptor(CDCI, &[(0x3203, &[0; 4]), (SAMPLE_RATE, bytes)]);
        let read = |parts: &[Vec<u8>]| read_all(parts).unwrap().rate;
        let ntsc = Rational {
            numerator: 30_000,
            denominator: 1001,
        };
        let stated = at(&rate(30_000, 1001));
        let mut open = pack(2);
        open[14] = 1;
        assert_eq!(read(&[pack(2), stated.clone()]), Some(ntsc));
        assert_eq!(read(&[pack(2), stated.clone(), stated.clone()]), Some(ntsc));
        for (why, parts) in [
            ("none is stated", vec![pack(2), cdci()]),
            (
                "the second states none",
                vec![pack(2), stated.clone(), cdci()],
            ),
            (
                "the first states none",
                vec![pack(2), cdci(), stated.clone()],
            ),
            (
                "they differ",
                vec![pack(2), stated.clone(), at(&rate(25, 1))],
            ),
            ("the header is not final", vec![open, stated]),
            ("it is 0", vec![pack(2), at(&rate(0, 1))]),
            ("it divides by 0", vec![pack(2), at(&rate(25, 0))]),
            ("it is negative", vec![pack(2), at(&rate(-25, 1))]),
            ("it is short", vec![pack(2), at(&rate(25, 1)[..7])]),
        ] {
            assert_eq!(read(&parts), None, "{why}");
        }
    }

    #[test]
    fn the_reference_levels_of_rgb_give_its_range() {
        let of = |layout: &[u8], black, white| read(&[pack(2), rgba(layout, black, white)]);
        let twelve = b"R\x0cG\x0cB\x0c\0\0\0\0\0\0\0\0\0\0";
        // The order matters to JPEG 2000 alone, whose code stream does not name its components.
        for (layout, black, white, range) in [
            (&twelve[..], 0, 4095, Some(Range::Full)),
            (twelve, 256, 3760, Some(Range::Narrow)),
            (twelve, 256, 4095, None),
            (twelve, 4095, 0, None),
            (b"B\x08G\x08R\x08F\x08", 16, 235, Some(Range::Narrow)),
            (b"R\x0aG\x0aB\x0aF\x02\0\0", 64, 940, Some(Range::Narrow)),
            (b"R\x0aG\x0aB\x0aF\x02\0\0", 0, 1023, Some(Range::Full)),
            (b"R\x10G\x10B\x10\0\0", 0, 65535, Some(Range::Full)),
            (b"R\x05G\x06B\x05", 0, 31, None),
            (b"R\xffG\xffB\xff", 0, 31, None),
            (&[0; 16], 0, 4095, Some(Range::Full)),
            (&[0; 16], 64, 940, Some(Range::Narrow)),
            (&[0; 16], 0, 65535, Some(Range::Full)),
            (&[0; 16], 0, 4000, None),
        ] {
            let Some(Samples::Rgb { range: found, .. }) = of(layout, black, white) else {
                panic!("{layout:?} {black} {white}");
            };
            assert_eq!(found, range, "{layout:?} {black} {white}");
        }
        assert_eq!(
            read(&[pack(2), descriptor(RGBA, &[(PIXEL_LAYOUT, twelve)])]),
            Some(Samples::Rgb {
                range: None,
                in_order: true
            })
        );
    }

    #[test]
    fn only_red_green_and_blue_with_filler_after_them_are_in_order() {
        for (layout, expected) in [
            (&b"R\x0cG\x0cB\x0c\0\0"[..], true),
            (b"R\x0cG\x0cB\x0c", true),
            (b"B\x0cG\x0cR\x0c\0\0", false),
            (b"G\x0cB\x0cR\x0c\0\0", false),
            (b"R\x0cG\x0cB\x0cF\x04\0\0", true),
            (b"R\x0aG\x0aB\x0aF\x02\0\0", true),
            (&[0; 16], true),
            (b"R\x0cG\x0cF\x04B\x0c\0\0", false),
            (b"F\x0cR\x0cG\x0cB\x0c\0\0", false),
            (b"R\x0cG\x0cB\x0cR\x0c\0\0", false),
        ] {
            let Some(Samples::Rgb { in_order, .. }) = read(&[pack(2), rgba(layout, 0, 4095)])
            else {
                panic!("{layout:?}");
            };
            assert_eq!(in_order, expected, "{layout:?}");
        }
    }

    #[test]
    fn an_item_of_a_set_that_passes_its_end_ends_the_reading() {
        const TAG: u16 = HIGHEST_REFERENCE_LEVEL;
        let mut set = TAG.to_be_bytes().to_vec();
        set.extend([0, 4, 0, 0, 0]);
        assert_eq!(number(&set, TAG), None);
        set.push(12);
        assert_eq!(number(&set, TAG), Some(12));
        assert_eq!(number(&set[..3], TAG), None);
        assert_eq!(number(&[0x34, 0x06, 0, 2, 0, 12], TAG), None);
    }
}
