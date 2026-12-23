//! What a JP2 header says the samples of a JPEG 2000 picture are.
//!
//! The header stands in front of the code stream in each packet, or once for a track of MOV or MP4,
//! in its sample description. FFmpeg's decoder reads only the first of the two. Why:
//! `docs/adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md`.

/// The box every JP2 file starts with (Rec. ITU-T T.800, Annex I.5.1).
const SIGNATURE: &[u8] = b"\0\0\0\x0cjP  \r\n\x87\n";
/// The header box and the boxes in it that name the colour space, hold a palette, say which component
/// a channel is, and give each channel its colour (Annex I.5.3).
const HEADER: &[u8; 4] = b"jp2h";
const COLOUR: &[u8; 4] = b"colr";
const PALETTE: &[u8; 4] = b"pclr";
const MAPPING: &[u8; 4] = b"cmap";
const CHANNELS: &[u8; 4] = b"cdef";
/// The method of a colour box that names the space by number, and two of the numbers.
const BY_NUMBER: u8 = 1;
const SRGB: u32 = 16;
const SYCC: u32 = 18;
/// How many channels a picture can have. FFmpeg decodes no more components.
const CHANNEL_COUNTS: std::ops::RangeInclusive<usize> = 1..=4;

/// The samples a JP2 header names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stated {
    Rgb,
    YCbCr,
    /// Another colour space, or two.
    Other,
    /// Something that FFmpeg's decoder can apply wrongly or not at all, so that the header counts
    /// against the picture, whatever it was decoded as: a palette, and channels in another order or
    /// of another kind.
    Unusable,
}

/// What the header in front of the code stream of a packet names, `None` where there is no header or
/// it names no colour space by number.
pub(crate) fn in_packet(packet: &[u8]) -> Option<Stated> {
    packet.starts_with(SIGNATURE).then(|| of_track(packet))?
}

/// The same for the boxes in the sample description of a track, which FFmpeg hands over and its
/// decoder does not look at.
pub(crate) fn of_track(boxes: &[u8]) -> Option<Stated> {
    let usable = contents(boxes, *PALETTE).next().is_none()
        && contents(boxes, *CHANNELS).all(in_order)
        && contents(boxes, *MAPPING).all(maps_in_order);
    if usable {
        number(boxes)
    } else {
        Some(Stated::Unusable)
    }
}

/// The colour space that the header in a run of boxes names by number.
fn number(boxes: &[u8]) -> Option<Stated> {
    contents(boxes, *COLOUR)
        .filter_map(|colour| {
            // The method, a precedence, an approximation, and the number.
            let (&[method, _, _, a, b, c, d], _) = colour.split_first_chunk()?;
            (method == BY_NUMBER).then(|| match u32::from_be_bytes([a, b, c, d]) {
                SRGB => Stated::Rgb,
                SYCC => Stated::YCbCr,
                _ => Stated::Other,
            })
        })
        .reduce(|first, second| {
            if first == second {
                first
            } else {
                Stated::Other
            }
        })
}

/// Whether a `cdef` box says what a header without one means: each channel is the colour of its
/// number, and at most the one after the colours is their opacity.
fn in_order(channels: &[u8]) -> bool {
    const COLOUR: u16 = 0;
    const OPACITY: u16 = 1;
    /// The colour that a channel for all of them belongs to.
    const WHOLE_PICTURE: u16 = 0;

    let Some((&count, channels)) = channels.split_first_chunk() else {
        return false;
    };
    // The number of the channel, its type and the colour it belongs to, of two bytes each.
    let (channels, rest) = channels.as_chunks::<6>();
    let mut channels: Vec<[u16; 3]> = channels
        .iter()
        .map(|&[a, b, c, d, e, f]| [[a, b], [c, d], [e, f]].map(u16::from_be_bytes))
        .collect();
    channels.sort_unstable();
    rest.is_empty()
        && CHANNEL_COUNTS.contains(&channels.len())
        && channels.len() == usize::from(u16::from_be_bytes(count))
        && (0..)
            .zip(&channels)
            .all(|(place, &[channel, kind, colour])| {
                let last = usize::from(place) + 1 == channels.len();
                channel == place
                    && match kind {
                        COLOUR => colour == channel + 1,
                        OPACITY => last && colour == WHOLE_PICTURE,
                        _ => false,
                    }
            })
}

/// Whether a `cmap` box without a palette takes the components as the channels in their order. FFmpeg
/// does not read the box.
fn maps_in_order(mapping: &[u8]) -> bool {
    // For each channel: the component, whether it goes through a palette, and the column of it.
    let (channels, rest) = mapping.as_chunks::<4>();
    rest.is_empty()
        && CHANNEL_COUNTS.contains(&channels.len())
        && (0..)
            .zip(channels)
            .all(|(place, &channel)| channel == [0, place, 0, 0])
}

/// The content of each box of `kind` in the headers in a run of boxes.
fn contents(boxes: &[u8], kind: [u8; 4]) -> impl Iterator<Item = &[u8]> {
    Boxes(boxes)
        .filter(|(kind, _)| kind == HEADER)
        .flat_map(|(_, header)| Boxes(header))
        .filter(move |&(found, _)| found == kind)
        .map(|(_, content)| content)
}

/// The type and the content of each box, up to one that is not whole.
struct Boxes<'a>(&'a [u8]);

impl<'a> Iterator for Boxes<'a> {
    type Item = ([u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        /// The length that says that the real one, of 8 bytes, follows the type.
        const LONG: u32 = 1;

        let (&length, rest) = self.0.split_first_chunk::<4>()?;
        let (&kind, rest) = rest.split_first_chunk::<4>()?;
        let (length, start) = match u32::from_be_bytes(length) {
            LONG => (u64::from_be_bytes(*rest.first_chunk()?), 16),
            length => (u64::from(length), 8),
        };
        let length = usize::try_from(length).ok()?;
        let content = self.0.get(start..length)?;
        self.0 = &self.0[length..];
        Some((kind, content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: [u8; 4], content: &[u8]) -> Vec<u8> {
        let length = u32::try_from(content.len() + 8).expect("a short box");
        [&length.to_be_bytes()[..], &kind, content].concat()
    }

    fn colour(method: u8, number: u32) -> Vec<u8> {
        boxed(
            *COLOUR,
            &[&[method, 0, 0][..], &number.to_be_bytes()].concat(),
        )
    }

    fn header(colours: &[Vec<u8>]) -> Vec<u8> {
        boxed(
            *HEADER,
            &[boxed(*b"ihdr", &[0; 14]), colours.concat()].concat(),
        )
    }

    #[test]
    fn a_header_names_the_samples_by_number() {
        for (number, expected) in [
            (16, Stated::Rgb),
            (18, Stated::YCbCr),
            (17, Stated::Other),
            (24, Stated::Other),
        ] {
            assert_eq!(
                of_track(&header(&[colour(1, number)])),
                Some(expected),
                "{number}"
            );
        }
        // Method 2 holds a colour profile in place of the number.
        assert_eq!(of_track(&header(&[colour(2, 16)])), None);
        assert_eq!(of_track(&header(&[])), None);
        assert_eq!(of_track(&colour(1, 16)), None, "outside a header");
    }

    /// The box that gives each channel its type and its colour.
    fn channels(channels: &[[u16; 3]]) -> Vec<u8> {
        let count = u16::try_from(channels.len()).expect("few channels");
        let fields = channels.iter().flatten().copied();
        let fields: Vec<u8> = [count]
            .into_iter()
            .chain(fields)
            .flat_map(u16::to_be_bytes)
            .collect();
        boxed(*CHANNELS, &fields)
    }

    /// A palette of two colours in three columns of 8 bits.
    fn palette() -> Vec<u8> {
        boxed(*PALETTE, &[0, 2, 3, 7, 7, 7, 0, 0, 0, 200, 100, 50])
    }

    /// The three channels as the three columns of a palette.
    fn through_a_palette() -> Vec<u8> {
        boxed(*MAPPING, &[0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 1, 2])
    }

    fn packet(header: &[u8]) -> Vec<u8> {
        [SIGNATURE, header, &boxed(*b"jp2c", b"\xff\x4f")].concat()
    }

    /// The type of a channel: a colour, opacity, premultiplied opacity, and nothing the file says.
    const COLOUR_OF: u16 = 0;
    const OPACITY: u16 = 1;
    const PREMULTIPLIED: u16 = 2;
    const UNSPECIFIED: u16 = 0xffff;

    #[test]
    fn channels_in_another_order_are_unusable() {
        let [c1, c2, c3] = [[0, COLOUR_OF, 1], [1, COLOUR_OF, 2], [2, COLOUR_OF, 3]];
        for (order, usable) in [
            (vec![c1, c2, c3], true),
            (vec![c3, c1, c2], true),
            (vec![c1, c2, c3, [3, OPACITY, 0]], true),
            (vec![c1], true),
            (vec![c1, [1, OPACITY, 0]], true),
            // Blue first, and the second and the third colour swapped.
            (vec![[0, COLOUR_OF, 3], c2, [2, COLOUR_OF, 1]], false),
            (vec![c1, [1, COLOUR_OF, 3], [2, COLOUR_OF, 2]], false),
            // Opacity first, which FFmpeg writes over the first colour.
            (
                vec![
                    [0, OPACITY, 0],
                    [1, COLOUR_OF, 1],
                    [2, COLOUR_OF, 2],
                    [3, COLOUR_OF, 3],
                ],
                false,
            ),
            (vec![c1, c2, c3, [3, PREMULTIPLIED, 0]], false),
            (vec![c1, c2, c3, [3, UNSPECIFIED, UNSPECIFIED]], false),
            (vec![c1, c2, c3, [3, OPACITY, 1]], false),
            (vec![c1, c2, [3, COLOUR_OF, 4]], false),
            // More channels than FFmpeg decodes.
            (
                vec![c1, c2, c3, [3, COLOUR_OF, 4], [4, COLOUR_OF, 5]],
                false,
            ),
        ] {
            for (colour, named) in [(colour(1, 18), Some(Stated::YCbCr)), (Vec::new(), None)] {
                let header = header(&[colour, channels(&order)]);
                let expected = if usable {
                    named
                } else {
                    Some(Stated::Unusable)
                };
                assert_eq!(of_track(&header), expected, "{order:?}");
                assert_eq!(in_packet(&packet(&header)), expected, "{order:?}");
            }
        }
        for damaged in [&[][..], &[0], &[0, 1], &[0, 0, 0]] {
            let header = header(&[colour(1, 18), boxed(*CHANNELS, damaged)]);
            assert_eq!(of_track(&header), Some(Stated::Unusable), "{damaged:?}");
        }
    }

    #[test]
    fn components_mapped_to_other_channels_are_unusable() {
        let direct = |[a, b, c]: [u8; 3]| boxed(*MAPPING, &[0, a, 0, 0, 0, b, 0, 0, 0, c, 0, 0]);
        // As many channels as wanted, in their order.
        let plain = |count: u8| {
            let channels: Vec<u8> = (0..count).flat_map(|place| [0, place, 0, 0]).collect();
            boxed(*MAPPING, &channels)
        };
        for (mapping, expected) in [
            (plain(1), Stated::Rgb),
            (plain(4), Stated::Rgb),
            (plain(0), Stated::Unusable),
            (plain(5), Stated::Unusable),
            (plain(u8::MAX), Stated::Unusable),
            (direct([0, 1, 2]), Stated::Rgb),
            (direct([2, 1, 0]), Stated::Unusable),
            (through_a_palette(), Stated::Unusable),
            (boxed(*MAPPING, &[0, 0, 0]), Stated::Unusable),
        ] {
            let header = header(&[colour(1, 16), mapping]);
            assert_eq!(of_track(&header), Some(expected), "{header:?}");
            assert_eq!(in_packet(&packet(&header)), Some(expected), "{header:?}");
        }
    }

    #[test]
    fn a_palette_is_unusable() {
        for boxes in [
            vec![colour(1, 16), palette(), through_a_palette()],
            vec![colour(1, 18), palette()],
            vec![palette()],
        ] {
            let header = header(&boxes);
            assert_eq!(of_track(&header), Some(Stated::Unusable), "{boxes:?}");
            let packet = packet(&header);
            assert_eq!(in_packet(&packet), Some(Stated::Unusable), "{boxes:?}");
        }
    }

    #[test]
    fn two_boxes_count_only_where_they_agree() {
        assert_eq!(
            of_track(&header(&[colour(1, 18), colour(1, 18)])),
            Some(Stated::YCbCr)
        );
        assert_eq!(
            of_track(&header(&[colour(1, 16), colour(1, 18)])),
            Some(Stated::Other)
        );
    }

    #[test]
    fn the_header_of_a_packet_stands_behind_the_signature() {
        let header = header(&[colour(1, 18)]);
        let file = [
            SIGNATURE,
            &boxed(*b"ftyp", b"jp2 \0\0\0\0jp2 "),
            &header,
            &boxed(*b"jp2c", b"\xff\x4f"),
        ]
        .concat();
        assert_eq!(in_packet(&file), Some(Stated::YCbCr));
        assert_eq!(in_packet(&header), None, "FFmpeg looks for the signature");
        assert_eq!(in_packet(b"\xff\x4f\xff\x51"), None);
        assert_eq!(in_packet(&[]), None);
    }

    #[test]
    fn a_length_of_eight_bytes_is_read_and_a_wrong_one_ends_the_boxes() {
        let header = header(&[colour(1, 16)]);
        let long = |length: u64| {
            [
                &b"\0\0\0\x01free"[..],
                &length.to_be_bytes(),
                b"four",
                &header,
            ]
            .concat()
        };
        assert_eq!(of_track(&long(20)), Some(Stated::Rgb));
        for length in [0, 15, 1000, u64::MAX] {
            assert_eq!(of_track(&long(length)), None, "{length}");
        }
        for length in 0..8 {
            assert_eq!(
                of_track(&[&[0, 0, 0, length], &b"free"[..], &header].concat()),
                None
            );
        }
        for end in 0..header.len() {
            assert_eq!(of_track(&header[..end]), None, "{end}");
        }
    }
}
