//! Reads how the sequence headers of an AV1 stream describe the colours, and whether they state
//! a frame rate, see [`crate::stated_rates`].
//!
//! FFmpeg's decoder for AV1, a wrapper of libdav1d, copies the primaries, the transfer function
//! and the matrix of a sequence header to its decoder context only when the header states them
//! (`libdav1d_init_params` in `libavcodec/libdav1d.c`), and a frame takes its tags from the
//! context. So a frame whose sequence header states no colours carries those of another header.
//! Why: `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use crate::colour_descriptions::{Description, Descriptions, Headers, Mixed};
use crate::h264::Bits;
use crate::stated_rates::{StatedRates, Ticks, Unstated};

/// The headers of AV1 that state the colours.
const SEQUENCE_HEADERS: Headers = Headers {
    one: "sequence header",
    many: "sequence headers",
    short: "header",
};

/// `OBU_SEQUENCE_HEADER`.
const SEQUENCE_HEADER: u8 = 1;

/// The colour descriptions of the sequence headers of one AV1 stream.
#[derive(Debug)]
pub(crate) struct ColourDescriptions {
    descriptions: Descriptions,
    /// Whether every sequence header states a frame rate.
    rates: StatedRates,
}

impl ColourDescriptions {
    /// Starts with the decoder configuration the stream carries, read as
    /// `libdav1d_parse_extradata` reads it: an `av1C` record of version 1, whose units follow
    /// its first four bytes, or units alone. FFmpeg passes over a record of another version.
    pub(crate) fn new(configuration: &[u8]) -> Self {
        /// The bytes of an `av1C` record before its units.
        const RECORD_HEAD: usize = 4;
        let mut descriptions = Self {
            descriptions: Descriptions::new("AV1", SEQUENCE_HEADERS),
            rates: StatedRates::new("AV1", SEQUENCE_HEADERS),
        };
        let units = match configuration {
            [marker, ..] if marker & 0x80 != 0 => {
                if marker & 0x7f == 1 {
                    configuration.get(RECORD_HEAD..).unwrap_or_default()
                } else {
                    &[]
                }
            }
            _ => configuration,
        };
        descriptions.units(units);
        descriptions
    }

    /// Reads a packet of the stream. An error once a sequence header, in this packet or one
    /// before, describes the colours in another way than the first.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Mixed> {
        self.units(data);
        self.descriptions.check()
    }

    /// An error once a sequence header read so far states no frame rate.
    pub(crate) fn rates(&self) -> Result<(), Unstated> {
        self.rates.check()
    }

    /// Takes the sequence headers among the units of some bytes, each with its size, as section
    /// 5 of the AV1 specification writes them. Reading stops where a unit runs past the end:
    /// libdav1d refuses such a packet, and FFmpeg reports it.
    fn units(&mut self, data: &[u8]) {
        let mut rest = data;
        while let [header, after @ ..] = rest {
            let kind = (header >> 3) & 0b1111;
            let extension = header & 0b100 != 0;
            let has_size = header & 0b10 != 0;
            let Some(after) = after.get(usize::from(extension)..) else {
                return;
            };
            let (payload, next) = if has_size {
                let Some((size, after)) = leb128(after) else {
                    return;
                };
                let Some(pair) = usize::try_from(size)
                    .ok()
                    .and_then(|size| after.split_at_checked(size))
                else {
                    return;
                };
                pair
            } else {
                (after, &[][..])
            };
            if kind == SEQUENCE_HEADER {
                let (description, rate) = sequence_header(&mut Bits::new(payload))
                    .unwrap_or((Description::Unread, false));
                self.descriptions.take(description);
                self.rates.take(rate);
            }
            rest = next;
        }
    }
}

/// A number in the `leb128()` code of the AV1 specification, at most eight bytes, and the bytes
/// after it.
fn leb128(data: &[u8]) -> Option<(u64, &[u8])> {
    let mut value = 0_u64;
    for (index, byte) in data.iter().take(8).enumerate() {
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, &data[index + 1..]));
        }
    }
    None
}

/// Reads a sequence header as far as its colour description, `sequence_header_obu()` and
/// `color_config()` in sections 5.5.1 and 5.5.2 of the AV1 specification: the description, and
/// whether the header states a frame rate. `None` when the header is cut short.
fn sequence_header(bits: &mut Bits) -> Option<(Description, bool)> {
    /// `seq_profile` of the professional profile, where 12 bits may follow the high bit depth.
    const PROFESSIONAL: u32 = 2;
    /// `seq_profile` of the high profile, which has no single-plane pictures.
    const HIGH: u32 = 1;
    /// BT.709 primaries, the transfer function of sRGB and the identity matrix: `CP_BT_709`,
    /// `TC_SRGB` and `MC_IDENTITY`, which leave out the range and give the full one.
    const SRGB: [u8; 3] = [1, 13, 0];
    let profile = bits.take(3)?;
    let _still_picture = bits.take(1)?;
    let reduced = bits.take(1)? == 1;
    let mut frame_ids = false;
    // A reduced header, of a still picture, has no timing information.
    let mut rate = false;
    if reduced {
        let _level = bits.take(5)?;
    } else {
        rate = operating_points(bits)?;
    }
    let width_bits = bits.take(4)? + 1;
    let height_bits = bits.take(4)? + 1;
    bits.skip(width_bits + height_bits)?;
    if !reduced {
        frame_ids = bits.take(1)? == 1;
    }
    if frame_ids {
        // `delta_frame_id_length_minus_2` and `additional_frame_id_length_minus_1`.
        bits.skip(4 + 3)?;
    }
    // `use_128x128_superblock`, `enable_filter_intra` and `enable_intra_edge_filter`.
    bits.skip(3)?;
    if !reduced {
        // `enable_interintra_compound`, `enable_masked_compound`, `enable_warped_motion` and
        // `enable_dual_filter`.
        bits.skip(4)?;
        let order_hint = bits.take(1)? == 1;
        if order_hint {
            // `enable_jnt_comp` and `enable_ref_frame_mvs`.
            bits.skip(2)?;
        }
        let screen_content_tools = if bits.take(1)? == 1 {
            // `seq_choose_screen_content_tools`: `SELECT_SCREEN_CONTENT_TOOLS`.
            2
        } else {
            bits.take(1)?
        };
        if screen_content_tools > 0 && bits.take(1)? == 0 {
            let _force_integer_motion_vectors = bits.take(1)?;
        }
        if order_hint {
            let _order_hint_bits = bits.take(3)?;
        }
    }
    // `enable_superres`, `enable_cdef` and `enable_restoration`.
    bits.skip(3)?;
    let high_bit_depth = bits.take(1)? == 1;
    if profile == PROFESSIONAL && high_bit_depth {
        let _twelve_bits = bits.take(1)?;
    }
    let single_plane = profile != HIGH && bits.take(1)? == 1;
    let colours = if bits.take(1)? == 1 {
        let mut byte = || bits.take(8).and_then(|value| u8::try_from(value).ok());
        Some([byte()?, byte()?, byte()?])
    } else {
        None
    };
    let full_range = if !single_plane && colours == Some(SRGB) {
        true
    } else {
        bits.take(1)? == 1
    };
    Some((
        Description::SignalType {
            full_range,
            colours,
        },
        rate,
    ))
}

/// Reads the timing and decoder model information of a sequence header that is not reduced,
/// and passes over its operating points: whether the timing information states a frame rate.
/// It does when it has a display tick, a time scale and an equal number of ticks per picture,
/// from which FFmpeg's parser takes the rate (`av1_parser_parse` in
/// `libavcodec/av1_parser.c`). Without the equal number FFmpeg takes the rate of the ticks,
/// which is not one of the frames.
fn operating_points(bits: &mut Bits) -> Option<bool> {
    let mut decoder_model = false;
    let mut buffer_delay_bits = 0;
    let mut rate = false;
    if bits.take(1)? == 1 {
        let ticks = Ticks::read(bits)?;
        if bits.take(1)? == 1 {
            rate = ticks.state_an_av1_rate(uvlc(bits)?);
        }
        decoder_model = bits.take(1)? == 1;
        if decoder_model {
            buffer_delay_bits = bits.take(5)? + 1;
            // `num_units_in_decoding_tick`, `buffer_removal_time_length_minus_1` and
            // `frame_presentation_time_length_minus_1`.
            bits.skip(32 + 5 + 5)?;
        }
    }
    let display_delay = bits.take(1)? == 1;
    let operating_points = bits.take(5)? + 1;
    for _ in 0..operating_points {
        let _idc = bits.take(12)?;
        let level = bits.take(5)?;
        if level > 7 {
            let _tier = bits.take(1)?;
        }
        if decoder_model && bits.take(1)? == 1 {
            // `decoder_buffer_delay`, `encoder_buffer_delay` and `low_delay_mode_flag`.
            bits.skip(2 * buffer_delay_bits + 1)?;
        }
        if display_delay && bits.take(1)? == 1 {
            let _initial_display_delay = bits.take(4)?;
        }
    }
    Some(rate)
}

/// A number in the `uvlc()` code of the AV1 specification: some zero bits, a one, and as many
/// more bits as there were zeros, 32 zeros or more standing for the largest number.
fn uvlc(bits: &mut Bits) -> Option<u32> {
    let mut zeros = 0;
    while bits.take(1)? == 0 {
        zeros += 1;
    }
    if zeros >= 32 {
        return Some(u32::MAX);
    }
    Some(bits.take(zeros)? + ((1_u32 << zeros) - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour_descriptions::from_bits;

    /// A sequence header of the main profile, not reduced, with one operating point of level 0
    /// and no timing information, 64 by 32 pixels, all tools off but the order hint, 8 bits, three
    /// planes, and the colour description and range given.
    fn sequence_header_bits(colours: &str, range: &str) -> String {
        format!(
            "000 0 0 0 0 00000 000000000000 00000 0101 0100 111111 11111 0 000 0000 1 00 0 0 \
             000 000 0 0 {colours} {range}"
        )
    }

    /// A unit with a size before it.
    fn unit(kind: u8, payload: &[u8]) -> Vec<u8> {
        [
            vec![kind << 3 | 0b10, u8::try_from(payload.len()).unwrap()],
            payload.to_vec(),
        ]
        .concat()
    }

    fn description(colours: &str, range: &str) -> Option<Description> {
        sequence_header(&mut Bits::new(&from_bits(&sequence_header_bits(
            colours, range,
        ))))
        .map(|(description, _)| description)
    }

    const BT709: &str = "1 00000001 00000001 00000001";

    fn message(check: Result<(), Mixed>) -> String {
        check
            .err()
            .map(|mixed| mixed.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn the_colour_description_of_a_sequence_header_is_read() {
        assert_eq!(
            description(BT709, "0"),
            Some(Description::SignalType {
                full_range: false,
                colours: Some([1, 1, 1])
            })
        );
        assert_eq!(
            description("0", "1"),
            Some(Description::SignalType {
                full_range: true,
                colours: None
            })
        );
        // sRGB leaves out the range, which is the full one.
        assert_eq!(
            description("1 00000001 00001101 00000000", ""),
            Some(Description::SignalType {
                full_range: true,
                colours: Some([1, 13, 0])
            })
        );
    }

    /// A sequence header with timing information of a display tick of `units` and a time scale
    /// of 30, an equal picture interval of uvlc(2) = 011 when `equal` holds, a decoder model of
    /// buffer delays of 5 bits, a display delay, and two operating points: one of level 8 with
    /// a tier, a decoder model and a display delay, one of level 0 without them.
    fn timed_header(units: u32, equal: bool) -> Option<(Description, bool)> {
        let interval = if equal { "1 011" } else { "0" };
        let bits = format!(
            "000 0 0 1 {units:032b} {:032b} {interval} 1 00100 {} 00000 00000 1 00001 \
             000000000000 01000 0 1 00000000000 1 0011 000000000000 00000 0 0 0101 0100 111111 \
             11111 0 000 0000 1 00 0 0 000 000 0 0 {BT709} 0",
            30,
            "0".repeat(32),
        );
        sequence_header(&mut Bits::new(&from_bits(&bits)))
    }

    const BT709_NARROW: Description = Description::SignalType {
        full_range: false,
        colours: Some([1, 1, 1]),
    };

    #[test]
    fn the_operating_points_and_timing_information_are_read() {
        assert_eq!(timed_header(1, true), Some((BT709_NARROW, true)));
        // FFmpeg takes no rate from a display tick of 0, and the rate of the ticks without an
        // equal picture interval.
        assert_eq!(timed_header(0, true), Some((BT709_NARROW, false)));
        assert_eq!(timed_header(1, false), Some((BT709_NARROW, false)));
        assert_eq!(
            sequence_header(&mut Bits::new(&from_bits(&sequence_header_bits(
                BT709, "0"
            )))),
            Some((BT709_NARROW, false))
        );
    }

    #[test]
    fn a_sequence_header_without_a_frame_rate_is_refused() {
        let timed = from_bits(&format!(
            "000 0 0 1 {:032b} {:032b} 1 1 0 0 00000 000000000000 00000 0101 0100 111111 11111 \
             0 000 0000 1 00 0 0 000 000 0 0 {BT709} 0",
            1, 30
        ));
        let mut descriptions = ColourDescriptions::new(&unit(SEQUENCE_HEADER, &timed));
        assert_eq!(descriptions.rates(), Ok(()));
        let untimed = from_bits(&sequence_header_bits(BT709, "0"));
        assert_eq!(
            descriptions.packet(&unit(SEQUENCE_HEADER, &untimed)),
            Ok(())
        );
        assert!(descriptions.rates().is_err());
    }

    #[test]
    fn a_reduced_sequence_header_is_read() {
        let bits = format!("000 1 1 00000 0101 0100 111111 11111 000 000 0 0 {BT709} 1");
        assert_eq!(
            sequence_header(&mut Bits::new(&from_bits(&bits))),
            Some((
                Description::SignalType {
                    full_range: true,
                    colours: Some([1, 1, 1])
                },
                false
            ))
        );
    }

    #[test]
    fn sequence_headers_that_describe_the_colours_differently_are_refused() {
        let none = unit(SEQUENCE_HEADER, &from_bits(&sequence_header_bits("0", "0")));
        let bt709 = unit(
            SEQUENCE_HEADER,
            &from_bits(&sequence_header_bits(BT709, "0")),
        );
        let temporal_delimiter = unit(2, &[]);
        let mut descriptions = ColourDescriptions::new(&[]);
        assert_eq!(
            descriptions.packet(&[temporal_delimiter.clone(), none.clone()].concat()),
            Ok(())
        );
        assert_eq!(descriptions.packet(&none), Ok(()));
        assert_eq!(
            message(descriptions.packet(&[temporal_delimiter, bt709].concat())),
            "the sequence headers of the AV1 stream describe the colours in two ways (narrow \
             range and no colours, then narrow range, primaries 1, transfer function 1, matrix \
             1), and FFmpeg can give a frame the colour tags of another header than its own"
        );
    }

    #[test]
    fn the_sequence_header_of_a_configuration_record_counts() {
        let bt709 = unit(
            SEQUENCE_HEADER,
            &from_bits(&sequence_header_bits(BT709, "0")),
        );
        let none = unit(SEQUENCE_HEADER, &from_bits(&sequence_header_bits("0", "0")));
        let record = [vec![0x81, 0, 0, 0], bt709.clone()].concat();
        assert_eq!(ColourDescriptions::new(&record).packet(&bt709), Ok(()));
        assert!(ColourDescriptions::new(&record).packet(&none).is_err());
        // FFmpeg passes over a record of another version.
        let other_version = [vec![0x82, 0, 0, 0], bt709].concat();
        assert_eq!(
            ColourDescriptions::new(&other_version).packet(&none),
            Ok(())
        );
    }

    #[test]
    fn a_sequence_header_cut_short_is_one_seizurecheck_cannot_read() {
        let header = from_bits(&sequence_header_bits(BT709, "0"));
        let cut = unit(SEQUENCE_HEADER, &header[..3]);
        assert_eq!(
            message(ColourDescriptions::new(&[]).packet(&cut)),
            "seizurecheck cannot read the colour description of a sequence header of the AV1 \
             stream, and FFmpeg can give a frame the colour tags of another header than its own"
        );
    }

    #[test]
    fn a_unit_without_a_size_runs_to_the_end_of_the_packet() {
        let header = from_bits(&sequence_header_bits(BT709, "0"));
        let none = unit(SEQUENCE_HEADER, &from_bits(&sequence_header_bits("0", "0")));
        let mut descriptions = ColourDescriptions::new(&none);
        let without_size = [vec![SEQUENCE_HEADER << 3], header].concat();
        assert!(descriptions.packet(&without_size).is_err());
    }

    #[test]
    fn numbers_in_the_codes_of_the_specification_are_read() {
        assert_eq!(leb128(&[0x96, 0x01, 7]), Some((150, &[7][..])));
        assert_eq!(leb128(&[0x80; 8]), None);
        assert_eq!(uvlc(&mut Bits::new(&from_bits("00101"))), Some(4));
        assert_eq!(
            uvlc(&mut Bits::new(&from_bits(&"0".repeat(32)))),
            Some(u32::MAX)
        );
    }
}
