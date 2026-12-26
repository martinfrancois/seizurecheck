//! Reads whether a picture says that it holds two fields, in codecs whose decoders do not mark the frame.
//!
//! FFmpeg's decoders of these codecs put the rows of both fields in their places and do not mark the frame as
//! interlaced. Only those of Canopus give the order, and that for the whole stream (`libavcodec/aic.c`,
//! `libavcodec/speedhqdec.c`, `libavcodec/magicyuv.c`, `libavcodec/hq_hqa.c`, `libavcodec/hqx.c` and
//! `libavcodec/cllc.c`). Why such a picture counts as interlaced:
//! `docs/adr/0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md`.

use ffmpeg_next::codec;
use seizurecheck_core::frame::FieldOrder;

/// The two fields of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodedFields {
    /// The picture says which field is shown first.
    Ordered(FieldOrder),
    /// The picture does not say which field is shown first.
    Unordered,
}

/// The fields that the picture in `packet` says it holds, or `None` for a whole picture, one of another codec
/// and one that the decoder refuses.
pub(crate) fn coded_fields(codec: codec::Id, packet: &[u8]) -> Option<CodedFields> {
    let two_fields = match codec {
        codec::Id::AIC => aic(packet),
        codec::Id::SPEEDHQ => speedhq(packet),
        codec::Id::MAGICYUV => magicyuv(packet),
        codec::Id::HQ_HQA | codec::Id::HQX | codec::Id::CLLC => {
            return canopus(packet).map(CodedFields::Ordered);
        }
        _ => None,
    };
    two_fields?.then_some(CodedFields::Unordered)
}

/// Whether an Apple Intermediate Codec picture holds two fields, as `aic_decode_header` reads it.
fn aic(packet: &[u8]) -> Option<bool> {
    const FIELDS: usize = 16;
    Some(packet.get(FIELDS)? >> 4 == 3)
}

/// Whether a `SpeedHQ` picture holds two fields, as `speedhq_decode_frame` reads it. The offset of the second
/// field is that of the first one, or stands 4 bytes before the end, where there is no second field.
fn speedhq(packet: &[u8]) -> Option<bool> {
    let offset = usize::try_from(little_endian(packet.get(1..4)?)).ok()?;
    Some(offset != 4 && offset != packet.len().checked_sub(4)?)
}

/// Whether a `MagicYUV` picture is interlaced, as `magy_decode_frame` reads it.
fn magicyuv(packet: &[u8]) -> Option<bool> {
    const FLAGS: usize = 12;
    const INTERLACED: u8 = 2;
    Some(packet.get(FLAGS)? & INTERLACED != 0)
}

/// The order of the fields in the part `FIEL` of the tag `INFO` before a Canopus picture, as
/// `ff_canopus_parse_info_tag` in `libavcodec/canopus.c` reads it, or `None` for a progressive picture and one
/// that states no order. That function does not check the name of the part.
fn canopus(packet: &[u8]) -> Option<FieldOrder> {
    /// Where the part starts, and where it states the order.
    const PART: usize = 40;
    const ORDER: usize = 48;

    let length = usize::try_from(little_endian(packet.get(4..8)?)).ok()?;
    let tag = packet.get(..length.checked_add(8)?)?;
    if !tag.starts_with(b"INFO") || !tag.get(PART..)?.starts_with(b"FIEL") {
        return None;
    }
    match little_endian(tag.get(ORDER..ORDER + 4)?) {
        0 => Some(FieldOrder::TopFieldFirst),
        1 => Some(FieldOrder::BottomFieldFirst),
        _ => None,
    }
}

/// The number that up to 4 bytes hold, the least significant byte first.
fn little_endian(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .rev()
        .fold(0, |number, &byte| number << 8 | u32::from(byte))
}

#[cfg(test)]
mod tests {
    use FieldOrder::{BottomFieldFirst, TopFieldFirst};

    use super::*;

    /// The tag `INFO` as Canopus writes it, with this value in its part `FIEL`, and the start of a picture.
    fn canopus(order: u32) -> Vec<u8> {
        [
            &b"INFO\x38\0\0\0"[..],
            &[0; 16],
            b"RDRT\x08\0\0\0",
            &[0xff; 8],
            b"FIEL\x08\0\0\0",
            &order.to_le_bytes(),
            &[0; 12],
            b"UVC\x0b",
        ]
        .concat()
    }

    #[test]
    fn a_canopus_picture_says_which_field_is_shown_first() {
        for codec in [codec::Id::HQ_HQA, codec::Id::HQX, codec::Id::CLLC] {
            for (value, expected) in [
                (0, Some(CodedFields::Ordered(TopFieldFirst))),
                (1, Some(CodedFields::Ordered(BottomFieldFirst))),
                (2, None),
                (256, None),
            ] {
                let fields = coded_fields(codec, &canopus(value));
                assert_eq!(fields, expected, "{codec:?} {value}");
            }
        }
    }

    #[test]
    fn a_canopus_picture_without_its_part_of_the_fields_states_no_order() {
        let read = |packet: &[u8]| coded_fields(codec::Id::HQX, packet);
        let whole = canopus(0);
        // A tag that ends before the order or behind the packet, and other names.
        for (place, byte) in [
            (4, 0x18),
            (4, 0x2b),
            (4, 0xff),
            (7, 0xff),
            (0, b'J'),
            (40, b'G'),
        ] {
            let mut changed = whole.clone();
            changed[place] = byte;
            assert_eq!(read(&changed), None, "{place} {byte}");
        }
        let mut shortest = whole.clone();
        shortest[4] = 0x2c;
        let fields = Some(CodedFields::Ordered(TopFieldFirst));
        assert_eq!(read(&shortest), fields);
        assert_eq!(read(&whole[..64]), fields);
        assert_eq!(read(&whole[..63]), None);
        assert_eq!(read(&[]), None);
    }

    #[test]
    fn an_apple_intermediate_picture_holds_two_fields_for_the_value_3() {
        let read = |value: u8| {
            let mut packet = [0; 24];
            packet[16] = value;
            coded_fields(codec::Id::AIC, &packet)
        };
        for two_fields in [0x30, 0x3f] {
            assert_eq!(read(two_fields), Some(CodedFields::Unordered));
        }
        for whole in [0, 0x03, 0x10, 0x20, 0x40, 0xf0] {
            assert_eq!(read(whole), None, "{whole}");
        }
        assert_eq!(coded_fields(codec::Id::AIC, &[0x30; 16]), None);
    }

    #[test]
    fn a_speedhq_picture_holds_two_fields_where_the_second_starts_elsewhere() {
        let read = |offset: u16| {
            let mut packet = [0; 700];
            packet[1..3].copy_from_slice(&offset.to_le_bytes());
            coded_fields(codec::Id::SPEEDHQ, &packet)
        };
        for two_fields in [5, 0x104, 695] {
            assert_eq!(read(two_fields), Some(CodedFields::Unordered));
        }
        for whole in [4, 696] {
            assert_eq!(read(whole), None, "{whole}");
        }
        assert_eq!(coded_fields(codec::Id::SPEEDHQ, &[9; 3]), None);
    }

    #[test]
    fn a_magicyuv_picture_holds_two_fields_with_the_second_flag() {
        let read = |flags: u8| {
            let mut packet = [0; 32];
            packet[12] = flags;
            coded_fields(codec::Id::MAGICYUV, &packet)
        };
        for two_fields in [2, 3, 0xff] {
            assert_eq!(read(two_fields), Some(CodedFields::Unordered));
        }
        for whole in [0, 1, 0xfd] {
            assert_eq!(read(whole), None, "{whole}");
        }
        assert_eq!(coded_fields(codec::Id::MAGICYUV, &[2; 12]), None);
    }

    #[test]
    fn another_codec_is_left_to_its_decoder() {
        for packet in [&canopus(0)[..], &[0x32; 64]] {
            assert_eq!(coded_fields(codec::Id::PRORES, packet), None);
        }
    }
}
