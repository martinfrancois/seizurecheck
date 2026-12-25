//! Reads whether uncompressed Avid video (`AVRn` and `AVUI`) stores the two fields of a frame one after the
//! other.
//!
//! FFmpeg's decoders weave such fields and do not mark the frame as interlaced (`libavcodec/avrndec.c` and
//! `libavcodec/avuidec.c`). Why the order is that of the fields in the file:
//! `docs/adr/0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md`.

use ffmpeg_next::codec;
use seizurecheck_core::frame::FieldOrder;

/// Why interlaced video with an odd number of rows gets no verdict.
const ODD_ROWS: &str = "interlaced uncompressed Avid video with an odd number of rows, of which the decoder leaves \
     out the last one";

/// The field stored first in each picture of a stream, or `None` for a stream of another codec and for one
/// that stores whole pictures. An error where the decoder does not fill every row of the frame.
pub(crate) fn field_stored_first(
    codec: codec::Id,
    height: u32,
    configuration: &[u8],
) -> Result<Option<FieldOrder>, &'static str> {
    let bottom_first = match codec {
        codec::Id::AVRN => avrn_stores_the_bottom_field_first(configuration),
        // FFmpeg gives the field stored first the bottom rows in the 486 rows of a 525-line picture.
        codec::Id::AVUI => (!avui_is_progressive(configuration)).then_some(height == 486),
        _ => None,
    };
    let Some(bottom_first) = bottom_first else {
        return Ok(None);
    };
    if !height.is_multiple_of(2) {
        return Err(ODD_ROWS);
    }
    Ok(Some(if bottom_first {
        FieldOrder::BottomFieldFirst
    } else {
        FieldOrder::TopFieldFirst
    }))
}

/// Whether the bottom field is stored first, or `None` where the configuration does not say that the picture
/// holds two fields, as `init` in `libavcodec/avrndec.c` reads it.
fn avrn_stores_the_bottom_field_first(configuration: &[u8]) -> Option<bool> {
    /// Where the length of the first part is, which ends 4 bytes later than it says.
    const LENGTH: usize = 4;
    /// Where the second part says which field is stored first.
    const FIRST_FIELD: usize = 24;

    let start = usize::from(*configuration.get(LENGTH)?) + 4;
    let part = configuration.get(start..)?;
    let first_field = *part.get(FIRST_FIELD)?;
    part.starts_with(b"1:1(").then_some(first_field == 1)
}

/// Whether the atom `APRG` says that the pictures are whole, as `avui_decode_frame` in
/// `libavcodec/avuidec.c` reads it. Without the atom they hold two fields.
fn avui_is_progressive(configuration: &[u8]) -> bool {
    /// The fewest bytes FFmpeg looks for an atom in, and where the atom has its value.
    const ATOM: usize = 24;
    const VALUE: usize = 19;

    let mut atoms = configuration;
    while atoms.len() >= ATOM {
        if atoms[4..].starts_with(b"APRGAPRG0001") {
            return atoms[VALUE] == 1;
        }
        let size = u32::from_be_bytes([atoms[0], atoms[1], atoms[2], atoms[3]]);
        match usize::try_from(size)
            .ok()
            .and_then(|size| atoms.get(size..))
        {
            Some(rest) if size != 0 => atoms = rest,
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use FieldOrder::{BottomFieldFirst, TopFieldFirst};

    use super::*;

    /// What Avid writes behind the format of an `AVRn` stream, with this value for the field stored first.
    fn avrn(first_field: u8) -> Vec<u8> {
        let mut configuration = vec![0; 64];
        configuration[0] = 0x2c;
        configuration[4] = 0x18;
        configuration[28..32].copy_from_slice(b"1:1(");
        configuration[52] = first_field;
        configuration
    }

    fn atom(name: &[u8], value: u32) -> Vec<u8> {
        [
            &24u32.to_be_bytes()[..],
            name,
            name,
            b"0001",
            &value.to_be_bytes(),
            &[0; 4],
        ]
        .concat()
    }

    #[test]
    fn the_configuration_of_avrn_says_which_field_is_stored_first() {
        let read = |configuration: &[u8]| field_stored_first(codec::Id::AVRN, 486, configuration);
        assert_eq!(read(&avrn(1)), Ok(Some(BottomFieldFirst)));
        assert_eq!(read(&avrn(2)), Ok(Some(TopFieldFirst)));
        assert_eq!(read(&avrn(0)), Ok(Some(TopFieldFirst)));
        assert_eq!(read(&avrn(1)[..53]), Ok(Some(BottomFieldFirst)));
        // Whole pictures: cut before the value, another name, and another place for the second part.
        assert_eq!(read(&avrn(1)[..52]), Ok(None));
        let mut whole = avrn(1);
        whole[31] = b' ';
        assert_eq!(read(&whole), Ok(None));
        let mut elsewhere = avrn(1);
        elsewhere[4] = 0x17;
        assert_eq!(read(&elsewhere), Ok(None));
        elsewhere[4] = 0xff;
        assert_eq!(read(&elsewhere), Ok(None));
        assert_eq!(read(&[]), Ok(None));
    }

    #[test]
    fn avui_holds_two_fields_unless_its_atom_says_otherwise() {
        let read = |configuration: &[u8]| field_stored_first(codec::Id::AVUI, 576, configuration);
        let progressive = atom(b"APRG", 1);
        let interlaced = atom(b"APRG", 2);
        let other = atom(b"ACLR", 1);
        assert_eq!(read(&progressive), Ok(None));
        assert_eq!(read(&[&other[..], &progressive].concat()), Ok(None));
        for configuration in [
            &interlaced[..],
            &[&other[..], &interlaced].concat(),
            &[&interlaced[..], &progressive].concat(),
            &other,
            &[],
            &progressive[..23],
            // An atom without a size, and one that reaches past the end.
            &[&[0; 24][..], &progressive].concat(),
            &[&[0xff; 24][..], &progressive].concat(),
        ] {
            assert_eq!(
                read(configuration),
                Ok(Some(TopFieldFirst)),
                "{configuration:?}"
            );
        }
        for (height, expected) in [
            (486, BottomFieldFirst),
            (484, TopFieldFirst),
            (488, TopFieldFirst),
        ] {
            let order = field_stored_first(codec::Id::AVUI, height, &interlaced);
            assert_eq!(order, Ok(Some(expected)), "{height}");
        }
    }

    #[test]
    fn two_fields_with_an_odd_number_of_rows_are_refused() {
        for (codec, two_fields, whole) in [
            (codec::Id::AVRN, avrn(1), Vec::new()),
            (codec::Id::AVUI, Vec::new(), atom(b"APRG", 1)),
        ] {
            assert_eq!(field_stored_first(codec, 63, &two_fields), Err(ODD_ROWS));
            assert_eq!(field_stored_first(codec, 63, &whole), Ok(None));
        }
    }

    #[test]
    fn another_codec_stores_no_fields_in_turn() {
        assert_eq!(field_stored_first(codec::Id::V210, 64, &avrn(1)), Ok(None));
    }
}
