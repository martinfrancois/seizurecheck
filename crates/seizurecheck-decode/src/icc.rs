//! The embedded ICC profiles that seizurecheck has colours for.
//!
//! A profile is recognised by all its bytes, because a file can give any profile any name. Why:
//! `docs/adr/0424-png-icc-profiles-are-recognised-by-their-contents.md` and
//! `docs/adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md`, and
//! for a video `docs/adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md`.

use std::iter;

use ffmpeg_next::color;
use seizurecheck_core::colour::PngGamma;
use sha3::{Digest as _, Sha3_256};

use crate::colour::{Medium, Tag, Tags};

/// The most bytes that are read of a profile. None that seizurecheck has colours for is near this long,
/// and the name stands in what is read.
pub(crate) const MOST_BYTES: u64 = 1 << 20;

/// The transfer function of every recognised profile.
const SRGB_CURVE: color::TransferCharacteristic = color::TransferCharacteristic::IEC61966_2_1;

/// The primaries of a recognised profile, whose curve is that of sRGB. The SHA3-256 of the entire
/// Compact ICC Profiles v4 file tells it. Both files have 480 bytes, so nothing larger is hashed.
pub(crate) fn primaries(profile: &[u8]) -> Option<color::Primaries> {
    const SRGB: [u8; 32] = [
        0x2b, 0xd3, 0x57, 0xe1, 0x8c, 0x4a, 0xfc, 0xe5, 0xfd, 0x84, 0x7e, 0x61, 0x04, 0x14, 0x40,
        0xf9, 0x08, 0xcb, 0xe3, 0x7c, 0xe5, 0x74, 0xce, 0x52, 0xb0, 0x32, 0x42, 0x75, 0x6a, 0x42,
        0x47, 0xc7,
    ];
    const DISPLAY_P3: [u8; 32] = [
        0x92, 0xcf, 0x43, 0xcc, 0x54, 0x39, 0xde, 0xef, 0x73, 0x54, 0x2b, 0xb2, 0xe4, 0x32, 0xac,
        0x02, 0x41, 0x76, 0x6c, 0x58, 0x4d, 0xc9, 0xee, 0x12, 0xda, 0x3a, 0x11, 0xd4, 0x9d, 0x8d,
        0xe6, 0xdb,
    ];
    if profile.len() != 480 {
        return None;
    }
    let digest: [u8; 32] = Sha3_256::digest(profile).into();
    match digest {
        SRGB => Some(color::Primaries::BT709),
        DISPLAY_P3 => Some(color::Primaries::SMPTE432),
        _ => None,
    }
}

/// The colour tags of an animated image or a video whose pictures carry `tags` and whose container
/// embeds `profile` and can state tags of its own. `gamma` is the one that PNG pictures state. A
/// profile states the primaries and the transfer function. The matrix and the range say how the
/// samples are stored, which no profile does, so those stay.
///
/// An error says why the colours cannot be told: a profile that is not recognised, or a container or
/// pictures that state another colour than the profile.
pub(crate) fn with_profile(
    medium: Medium,
    tags: Tags,
    gamma: Option<PngGamma>,
    container: Option<Tags>,
    profile: Option<&[u8]>,
) -> Result<Tags, String> {
    let Some(profile) = profile else {
        return Ok(tags);
    };
    let (what, replacement) = match medium {
        Medium::Image => ("image", "to sRGB and export it without a profile"),
        Medium::Video => (
            "video",
            "to BT.709 and export it with colour tags and without a profile",
        ),
    };
    let named = description(profile).map_or_else(
        || "without a name".to_owned(),
        |name| format!("named {name:?}"),
    );
    let Some(primaries) = primaries(profile) else {
        return Err(format!(
            "the {what} has an unsupported ICC profile {named}. Convert the {what} {replacement}"
        ));
    };
    let with_profile = Tags {
        primaries: Tag::Named(primaries),
        transfer: Tag::Named(SRGB_CURVE),
        ..tags
    };
    let differs = |tags: &Tags| {
        (tags.primaries != Tag::Named(color::Primaries::Unspecified)
            && tags.primaries != with_profile.primaries)
            || (tags.transfer != Tag::Named(color::TransferCharacteristic::Unspecified)
                && tags.transfer != with_profile.transfer)
    };
    let others = [
        ("container states", container),
        ("pictures state", Some(tags)),
    ];
    let other = others
        .into_iter()
        .find_map(|(stating, tags)| Some((stating, tags.filter(differs)?.to_string())))
        .or_else(|| Some(("pictures state", format!("the PNG gamma {}", gamma?))));
    if let Some((stating, colours)) = other {
        return Err(format!(
            "the {what} has an ICC profile {named}, and its {stating} other colours: {colours}. \
             Export the {what} with one of the two"
        ));
    }
    Ok(with_profile)
}

/// The name a profile gives itself in its `desc` tag, in the form of version 4 (ICC.1:2022, 10.15)
/// or of version 2 (ICC.1:2001-04, 6.5.17), if it can be read.
fn description(profile: &[u8]) -> Option<String> {
    /// The header of a profile, before its table of tags.
    const HEADER: usize = 128;
    /// A signature, an offset and a length for each tag.
    const ENTRY: usize = 12;
    /// More than a name takes in a message.
    const LONGEST: usize = 100;

    let number = |at: usize| -> Option<usize> {
        let bytes = profile.get(at..at.checked_add(4)?)?.try_into().ok()?;
        usize::try_from(u32::from_be_bytes(bytes)).ok()
    };
    let start = (0..number(HEADER)?)
        .map(|index| HEADER + 4 + index * ENTRY)
        .take_while(|&entry| entry < profile.len())
        .find(|&entry| profile[entry..].starts_with(b"desc"))
        .and_then(|entry| number(entry + 4))?;
    let tag = profile.get(start..)?;
    let name: String = if tag.starts_with(b"mluc") {
        // The first of the translated names: its language and country, its length and its place.
        let length = number(start + 20)?;
        let text = tag.get(number(start + 24)?..)?;
        let units = text.get(..length)?.as_chunks::<2>().0.iter();
        char::decode_utf16(units.map(|&unit| u16::from_be_bytes(unit)))
            .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
            .take(LONGEST)
            .collect()
    } else if tag.starts_with(b"desc") {
        let mut text = tag.get(12..)?.iter().take(number(start + 8)?);
        iter::from_fn(|| text.next().copied().filter(|&byte| byte != 0))
            .map(char::from)
            .take(LONGEST)
            .collect()
    } else {
        return None;
    };
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING_STATED: Tags = Tags {
        primaries: Tag::Named(color::Primaries::Unspecified),
        transfer: Tag::Named(color::TransferCharacteristic::Unspecified),
        space: Tag::Named(color::Space::BT470BG),
        range: Tag::Named(color::Range::JPEG),
    };

    /// The data of an `iCCP` chunk that holds a profile in one zlib block stored as it is, between
    /// the 13 bytes of the name and the headers and a checksum.
    macro_rules! profile {
        ($name:literal) => {{
            let chunk = include_bytes!(concat!("../../seizurecheck-cli/tests/support/icc/", $name));
            chunk[13..chunk.len() - 4].to_vec()
        }};
    }

    #[test]
    fn a_recognised_profile_states_the_primaries_and_the_curve() {
        assert_eq!(
            with_profile(Medium::Video, NOTHING_STATED, None, None, None),
            Ok(NOTHING_STATED)
        );
        for (profile, primaries) in [
            (profile!("sRGB-v4.iccp"), color::Primaries::BT709),
            (profile!("DisplayP3-v4.iccp"), color::Primaries::SMPTE432),
        ] {
            let stated = Tags {
                primaries: Tag::Named(primaries),
                transfer: Tag::Named(SRGB_CURVE),
                ..NOTHING_STATED
            };
            for container in [None, Some(NOTHING_STATED), Some(stated)] {
                for pictures in [NOTHING_STATED, stated] {
                    let tags =
                        with_profile(Medium::Video, pictures, None, container, Some(&profile));
                    assert_eq!(tags, Ok(stated));
                }
            }
        }
    }

    #[test]
    fn a_profile_beside_other_stated_colours_is_refused() {
        for tags in [
            Tags {
                primaries: Tag::Named(color::Primaries::BT709),
                ..NOTHING_STATED
            },
            Tags {
                transfer: Tag::Named(color::TransferCharacteristic::SMPTE2084),
                ..NOTHING_STATED
            },
        ] {
            let profile = profile!("DisplayP3-v4.iccp");
            for (pictures, container, stating) in [
                (tags, None, "pictures state"),
                (tags, Some(NOTHING_STATED), "pictures state"),
                (NOTHING_STATED, Some(tags), "container states"),
                (tags, Some(tags), "container states"),
            ] {
                let reason = with_profile(Medium::Video, pictures, None, container, Some(&profile))
                    .unwrap_err();
                let start = format!(
                    "the video has an ICC profile named \"sP3\", and its {stating} other colours: "
                );
                assert!(reason.starts_with(&start), "{reason}");
            }
        }
    }

    #[test]
    fn a_profile_beside_the_gamma_of_png_pictures_is_refused() {
        // FFmpeg gives this gamma no colour tag.
        let gamma = PngGamma::new(50_994);
        let profile = profile!("sRGB-v4.iccp");
        assert_eq!(
            with_profile(Medium::Video, NOTHING_STATED, gamma, None, Some(&profile)),
            Err(
                "the video has an ICC profile named \"sRGB\", and its pictures state other colours: the \
                 PNG gamma 0.50994. Export the video with one of the two"
                    .to_owned()
            )
        );
        assert_eq!(
            with_profile(Medium::Video, NOTHING_STATED, gamma, None, None),
            Ok(NOTHING_STATED)
        );
    }

    #[test]
    fn a_profile_that_is_not_recognised_is_refused_by_its_name() {
        let mut one_byte_more = profile!("sRGB-v4.iccp");
        one_byte_more.push(0);
        let mut one_bit_other = profile!("sRGB-v4.iccp");
        one_bit_other[479] ^= 1;
        for (profile, named) in [
            (one_byte_more, "named \"sRGB\""),
            (one_bit_other, "named \"sRGB\""),
            (profile!("scRGB-v2.iccp"), "named \"cRGB\""),
            (Vec::new(), "without a name"),
            (vec![0xff; 480], "without a name"),
        ] {
            for (medium, reason) in [
                (
                    Medium::Image,
                    format!(
                        "the image has an unsupported ICC profile {named}. Convert the image to sRGB \
                         and export it without a profile"
                    ),
                ),
                (
                    Medium::Video,
                    format!(
                        "the video has an unsupported ICC profile {named}. Convert the video to \
                         BT.709 and export it with colour tags and without a profile"
                    ),
                ),
            ] {
                let tags = with_profile(medium, NOTHING_STATED, None, None, Some(&profile));
                assert_eq!(tags, Err(reason));
            }
        }
    }

    #[test]
    fn a_profile_cut_anywhere_has_a_name_or_none() {
        for profile in [profile!("sRGB-v4.iccp"), profile!("scRGB-v2.iccp")] {
            for length in 0..profile.len() {
                let name = description(&profile[..length]);
                assert!(
                    name.is_none_or(|name| "sRGB cRGB".contains(&name)),
                    "{length} bytes"
                );
            }
        }
    }
}
