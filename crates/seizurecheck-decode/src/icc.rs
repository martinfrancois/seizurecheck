//! The embedded ICC profiles that seizurecheck has colours for: those that mean sRGB or Display P3.
//!
//! A profile is recognised by its primaries and curves, because a file can give any profile any name, and
//! many files hold the same colours in other bytes. Why:
//! `docs/adr/0618-an-icc-profile-is-recognised-by-its-primaries-and-curves.md`. What it means for a file:
//! `docs/adr/0424-png-icc-profiles-are-recognised-by-their-contents.md`,
//! `docs/adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md`, and
//! for a video `docs/adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md` and
//! `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

use std::iter;

use ffmpeg_next::color;
use seizurecheck_core::colour::PngGamma;

use crate::colour::{Medium, Tag, Tags};

/// The most bytes that are read of a profile. A profile that means sRGB or Display P3 is much shorter, and
/// one whose curves or primaries stand further on is not recognised.
pub(crate) const MOST_BYTES: u64 = 1 << 20;

/// The transfer function of every recognised profile.
const SRGB_CURVE: color::TransferCharacteristic = color::TransferCharacteristic::IEC61966_2_1;

/// The header of a profile, before its table of tags.
const HEADER: usize = 128;

/// The places of red, green and blue in the colour space of the profile, in units of 1/65,536: the tags
/// `rXYZ`, `gXYZ` and `bXYZ`, each with X, Y and Z. They are those of the Compact ICC Profiles v4.
type Colorants = [[i32; 3]; 3];
/// The colour spaces a profile can mean, each with the code of its primaries (ITU-T H.273, 8.1).
const KNOWN: [(color::Primaries, u8, Colorants); 2] = [
    (
        color::Primaries::BT709,
        1,
        [
            [28_576, 14_578, 911],
            [25_238, 46_985, 6_362],
            [9_376, 3_973, 46_788],
        ],
    ),
    (
        color::Primaries::SMPTE432,
        12,
        [
            [33_759, 15_807, -69],
            [19_135, 45_367, 2_745],
            [10_296, 4_362, 51_385],
        ],
    ),
];

/// How far each number of a colorant may be from the known one, in units of 1/65,536. The measured profiles
/// that mean the same differ by up to 15, as they round and adapt the white point in other ways, and
/// colorants calculated from the chromaticities by up to 20. ADR 0618 has the measurement.
const COLORANT_TOLERANCE: u32 = 32;

/// The part of a step between two values of 8 bits by which a curve may be off the sRGB curve: what
/// rounding to 8 bits can move a value.
const CURVE_TOLERANCE: f64 = 0.5;

/// The primaries of a profile that means sRGB or Display P3, whose curve is that of sRGB. `None` for any
/// other profile, and for one with a tag that a viewer can follow in place of the primaries and curves,
/// unless that is a code of the same colours. It reads the first [`MOST_BYTES`] alone.
pub(crate) fn primaries(profile: &[u8]) -> Option<color::Primaries> {
    /// Tables of colours (ICC.1:2022, 9.2), and a tone mapping of HDR.
    const IN_PLACE_OF_THEM: [[u8; 4]; 8] = [
        *b"A2B0", *b"A2B1", *b"A2B2", *b"D2B0", *b"D2B1", *b"D2B2", *b"D2B3", *b"HAGC",
    ];
    let most = usize::try_from(MOST_BYTES).ok()?;
    let profile = &profile[..profile.len().min(most)];
    // The colour spaces of the samples and of the table of tags, and the signature of each profile.
    if profile.get(16..24)? != b"RGB XYZ " || profile.get(36..40)? != b"acsp" {
        return None;
    }
    let holds = |name| entries(profile, name).next().is_some();
    if IN_PLACE_OF_THEM.into_iter().any(holds) {
        return None;
    }
    // The three curves are often the same data, which one comparison answers.
    let mut before = None;
    for name in [*b"rTRC", *b"gTRC", *b"bTRC"] {
        let curve = tag(profile, name)?;
        if before != Some(curve) && !is_srgb(&Curve::read(curve)?) {
            return None;
        }
        before = Some(curve);
    }
    let mut colorants: Colorants = [[0; 3]; 3];
    let names = [*b"rXYZ", *b"gXYZ", *b"bXYZ"];
    for (name, colorant) in names.into_iter().zip(&mut colorants) {
        let numbers = tag(profile, name)?.strip_prefix(b"XYZ \0\0\0\0")?;
        *colorant = [fixed(numbers, 0)?, fixed(numbers, 4)?, fixed(numbers, 8)?];
    }
    let is_close = |known: &Colorants| {
        known
            .as_flattened()
            .iter()
            .zip(colorants.as_flattened())
            .all(|(known, number)| known.abs_diff(*number) <= COLORANT_TOLERANCE)
    };
    let (primaries, code, _) = KNOWN.iter().find(|(_, _, known)| is_close(known))?;
    // A viewer can follow this code (ICC.1:2022, 9.2) in place of the numbers, so it has to say the same:
    // the primaries, the sRGB curve, RGB without a matrix, and the full range (ITU-T H.273, clause 8).
    if holds(*b"cicp") {
        let stated = tag(profile, *b"cicp")?.strip_prefix(b"cicp\0\0\0\0")?;
        if stated != [*code, 13, 0, 1] {
            return None;
        }
    }
    Some(*primaries)
}

/// A curve from a sample to light, both from 0 to 1 (ICC.1:2022, 10.6 and 10.18).
enum Curve {
    /// Values at even distances, in units of 1/65,535, with straight lines between them.
    Table(Vec<u16>),
    /// `(a * x + b) ^ g + e` from `d` on, and `c * x + f` below it.
    Formula {
        g: f64,
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f: f64,
    },
}

impl Curve {
    /// The curve in the data of a tag. `None` for a form that cannot be the sRGB curve, which has a straight
    /// part and a power: a power alone, or no curve.
    fn read(tag: &[u8]) -> Option<Self> {
        if let Some(table) = tag.strip_prefix(b"curv\0\0\0\0") {
            let count = usize::try_from(number(table, 0)?).ok()?;
            let values = table.get(4..)?.get(..count.checked_mul(2)?)?;
            let values = values.as_chunks::<2>().0.iter();
            return (count > 1)
                .then(|| Self::Table(values.map(|&value| u16::from_be_bytes(value)).collect()));
        }
        let formula = tag.strip_prefix(b"para\0\0\0\0")?;
        let parameter = |index: usize| Some(f64::from(fixed(formula, 4 + 4 * index)?) / 65_536.0);
        let (e, f) = match formula.get(..2)? {
            [0, 3] => (0.0, 0.0),
            [0, 4] => (parameter(5)?, parameter(6)?),
            _ => return None,
        };
        Some(Self::Formula {
            g: parameter(0)?,
            a: parameter(1)?,
            b: parameter(2)?,
            c: parameter(3)?,
            d: parameter(4)?,
            e,
            f,
        })
    }

    /// The light of `sample`.
    fn light(&self, sample: f64) -> f64 {
        match self {
            Self::Table(values) => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a table is much shorter than 2^52 values"
                )]
                let place = sample * (values.len() - 1) as f64;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "the place is from 0 to the last value"
                )]
                let index = (libm::floor(place) as usize).min(values.len() - 2);
                let (before, after) = (f64::from(values[index]), f64::from(values[index + 1]));
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a table is much shorter than 2^52 values"
                )]
                let share = place - index as f64;
                (before + (after - before) * share) / 65_535.0
            }
            &Self::Formula {
                g,
                a,
                b,
                c,
                d,
                e,
                f,
            } => {
                if sample >= d {
                    libm::pow(a * sample + b, g) + e
                } else {
                    c * sample + f
                }
            }
        }
    }
}

/// Whether a curve is the sRGB curve within [`CURVE_TOLERANCE`].
fn is_srgb(curve: &Curve) -> bool {
    const STEP: f64 = 1.0 / 255.0;
    const VALUES_OF_12_BITS: u32 = 4_095;
    // IEC 61966-2-1.
    let srgb = |sample: f64| {
        if sample <= 0.040_45 {
            sample / 12.92
        } else {
            libm::pow((sample + 0.055) / 1.055, 2.4)
        }
    };
    let table = match curve {
        Curve::Table(values) => u32::try_from(values.len() - 1).ok(),
        Curve::Formula { .. } => None,
    };
    // At even distances, and at each value of a table.
    [Some(VALUES_OF_12_BITS), table]
        .into_iter()
        .flatten()
        .all(|parts| {
            (0..=parts).all(|part| {
                let sample = f64::from(part) / f64::from(parts);
                let above = (sample + STEP).min(1.0);
                let allowed = (srgb(above) - srgb(above - STEP)) * CURVE_TOLERANCE;
                // False for a power that is not a number, too.
                (curve.light(sample) - srgb(sample)).abs() <= allowed
            })
        })
}

/// The number of 32 bits at `at`.
fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

/// The signed number in units of 1/65,536 at `at`.
fn fixed(bytes: &[u8], at: usize) -> Option<i32> {
    number(bytes, at).map(u32::cast_signed)
}

/// A signature, an offset and a length for each tag.
const ENTRY: usize = 12;

/// The entries of the tag `name` in the table of a profile.
fn entries(profile: &[u8], name: [u8; 4]) -> impl Iterator<Item = &[u8; ENTRY]> {
    let count = number(profile, HEADER).and_then(|count| usize::try_from(count).ok());
    let table = profile.get(HEADER + 4..).unwrap_or_default();
    table
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .take(count.unwrap_or(0))
        .filter(move |entry| entry.starts_with(&name))
}

/// The data of the tag `name`. `None` where the profile has no such tag or ends before it does, and where
/// it has two of them, as readers can differ in which one they take.
fn tag(profile: &[u8], name: [u8; 4]) -> Option<&[u8]> {
    let mut entries = entries(profile, name);
    let entry = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    let field = |at| usize::try_from(number(entry, at)?).ok();
    let start = field(4)?;
    profile.get(start..start.checked_add(field(8)?)?)
}

/// The colour tags of an animated image or a video whose pictures carry `tags`, whose container or pictures
/// hold `profile`, and whose container can state tags of its own. `gamma` is the one that PNG pictures state. A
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
    /// More than a name takes in a message.
    const LONGEST: usize = 100;

    let tag = tag(profile, *b"desc")?;
    let length = |at: usize| usize::try_from(number(tag, at)?).ok();
    let name: String = if tag.starts_with(b"mluc") {
        // The first of the translated names: its language and country, its length and its place.
        let text = tag.get(length(24)?..)?.get(..length(20)?)?;
        let units = text.as_chunks::<2>().0.iter();
        char::decode_utf16(units.map(|&unit| u16::from_be_bytes(unit)))
            .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
            .take(LONGEST)
            .collect()
    } else if tag.starts_with(b"desc") {
        let mut text = tag.get(12..)?.iter().take(length(8)?);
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
            // Curves in tables of 182 and 20 values.
            (profile!("sRGB-v2-magic.iccp"), color::Primaries::BT709),
            (profile!("sRGB-v2-nano.iccp"), color::Primaries::BT709),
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
        let gamma_of_2_2 = with_curves(&profile!("sRGB-v4.iccp"), &GAMMA_OF_2_2);
        for (profile, named) in [
            (gamma_of_2_2, "named \"sRGB\""),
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

    /// A copy of a profile whose tag `name` has other data.
    fn with_tag(profile: &[u8], name: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut profile = profile.to_vec();
        let entry = HEADER + 4 + ENTRY * index_of(&profile, name);
        let start = u32::try_from(profile.len()).expect("a short profile");
        let length = u32::try_from(data.len()).expect("a short tag");
        profile[entry + 4..entry + 8].copy_from_slice(&start.to_be_bytes());
        profile[entry + 8..entry + 12].copy_from_slice(&length.to_be_bytes());
        profile.extend_from_slice(data);
        profile
    }

    fn index_of(profile: &[u8], name: [u8; 4]) -> usize {
        profile[HEADER + 4..]
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .position(|entry| entry.starts_with(&name))
            .expect("the tag")
    }

    fn with_curves(profile: &[u8], data: &[u8]) -> Vec<u8> {
        [*b"rTRC", *b"gTRC", *b"bTRC"]
            .into_iter()
            .fold(profile.to_vec(), |profile, name| {
                with_tag(&profile, name, data)
            })
    }

    /// A table of one value is a power, in units of 1/256.
    const GAMMA_OF_2_2: [u8; 14] = *b"curv\0\0\0\0\0\0\0\x01\x02\x33";

    fn table(values: &[u16]) -> Vec<u8> {
        let count = u32::try_from(values.len()).expect("a short table");
        let values = values.iter().flat_map(|value| value.to_be_bytes());
        [&b"curv\0\0\0\0"[..], &count.to_be_bytes()]
            .concat()
            .into_iter()
            .chain(values)
            .collect()
    }

    /// A curve of the type `kind` with parameters in units of 1/65,536.
    fn formula(kind: u8, parameters: &[i32]) -> Vec<u8> {
        let parameters = parameters.iter().flat_map(|value| value.to_be_bytes());
        [&b"para\0\0\0\0\0"[..], &[kind, 0, 0]]
            .concat()
            .into_iter()
            .chain(parameters)
            .collect()
    }

    /// The parameters g, a, b, c and d of the sRGB curve.
    const SRGB_PARAMETERS: [i32; 5] = [157_286, 62_119, 3_417, 5_072, 2_651];

    /// The sRGB curve in a table of 1,024 values, as the widespread profile sRGB IEC61966-2.1 has it.
    fn table_of_1024() -> Vec<u16> {
        (0..1_024)
            .map(|index| {
                let sample = f64::from(index) / 1_023.0;
                let light = if sample <= 0.040_45 {
                    sample / 12.92
                } else {
                    libm::pow((sample + 0.055) / 1.055, 2.4)
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "light is from 0 to 1"
                )]
                let value = libm::round(light * 65_535.0) as u16;
                value
            })
            .collect()
    }

    #[test]
    fn a_colorant_may_be_off_by_32_parts_of_65536() {
        for (profile, primaries_of_it) in [
            (profile!("sRGB-v4.iccp"), color::Primaries::BT709),
            (profile!("DisplayP3-v4.iccp"), color::Primaries::SMPTE432),
        ] {
            for name in [*b"rXYZ", *b"gXYZ", *b"bXYZ"] {
                for at in [8, 12, 16] {
                    for (off, expected) in [
                        (-33, None),
                        (-32, Some(primaries_of_it)),
                        (32, Some(primaries_of_it)),
                        (33, None),
                    ] {
                        let mut data = tag(&profile, name).expect("the tag").to_vec();
                        let number = fixed(&data, at).expect("a number") + off;
                        data[at..at + 4].copy_from_slice(&number.to_be_bytes());
                        assert_eq!(
                            primaries(&with_tag(&profile, name, &data)),
                            expected,
                            "{} {at} {off}",
                            name.escape_ascii()
                        );
                    }
                }
            }
        }
    }

    /// Near half of the range a step of 8 bits is 239.3 of 65,535, and the curve has 14,056.9 at the
    /// value 512 of the 1,024. Half of the step to each side is from 13,937.2 to 14,176.5.
    #[test]
    fn a_curve_may_be_off_by_half_a_step_of_8_bits() {
        let profile = profile!("sRGB-v4.iccp");
        assert_eq!(table_of_1024()[512], 14_057);
        for (value, expected) in [
            (13_937, None),
            (13_938, Some(color::Primaries::BT709)),
            (14_057, Some(color::Primaries::BT709)),
            (14_176, Some(color::Primaries::BT709)),
            (14_177, None),
        ] {
            let mut values = table_of_1024();
            values[512] = value;
            assert_eq!(
                primaries(&with_curves(&profile, &table(&values))),
                expected,
                "{value}"
            );
        }
    }

    #[test]
    fn a_table_finer_than_12_bits_is_checked_at_each_value() {
        let mut values = Vec::new();
        for pair in table_of_1024().windows(2) {
            let (before, after) = (u32::from(pair[0]), u32::from(pair[1]));
            values.extend((0..16).map(|part| {
                u16::try_from(before + (after - before) * part / 16).expect("between the two")
            }));
        }
        values.push(u16::MAX);
        let profile = profile!("sRGB-v4.iccp");
        assert_eq!(
            primaries(&with_curves(&profile, &table(&values))),
            Some(color::Primaries::BT709)
        );
        // 16,368 parts are not a multiple of 4,095, so the even samples miss this value.
        values[8_001] = 0;
        assert_eq!(primaries(&with_curves(&profile, &table(&values))), None);
    }

    #[test]
    fn a_formula_is_the_srgb_curve_in_the_two_forms_with_a_straight_part() {
        // The parameters e and f of the longer form.
        let with = |last: [i32; 2]| [&SRGB_PARAMETERS[..], &last].concat();
        let changed = |index: usize, value: i32| {
            let mut parameters = SRGB_PARAMETERS;
            parameters[index] = value;
            parameters
        };
        for (data, expected) in [
            (formula(3, &SRGB_PARAMETERS), true),
            (formula(4, &with([0, 0])), true),
            // Half of a step is 9.9 of 65,536 at black.
            (formula(4, &with([0, 9])), true),
            (formula(4, &with([0, 10])), false),
            (formula(4, &with([200, 0])), false),
            (formula(3, &changed(0, 163_840)), false),
            // The power of a negative number is no number.
            (formula(3, &changed(2, -65_536)), false),
            // Too few parameters, and forms without a straight part.
            (formula(4, &SRGB_PARAMETERS), false),
            (formula(0, &[144_179]), false),
            (formula(1, &SRGB_PARAMETERS[..3]), false),
            (formula(2, &changed(3, 0)[..4]), false),
            (formula(5, &SRGB_PARAMETERS), false),
        ] {
            let profile = with_curves(&profile!("sRGB-v4.iccp"), &data);
            assert_eq!(primaries(&profile).is_some(), expected, "{data:?}");
        }
    }

    #[test]
    fn a_table_without_the_values_it_counts_is_not_read() {
        let profile = profile!("sRGB-v4.iccp");
        let data = table(&table_of_1024());
        for (length, count, expected) in [
            (data.len(), 1_024, true),
            (data.len() - 1, 1_024, false),
            (data.len(), 1_025, false),
            (data.len(), u32::MAX, false),
            (data.len(), 1, false),
            (data.len(), 0, false),
        ] {
            let mut data = data[..length].to_vec();
            data[8..12].copy_from_slice(&u32::to_be_bytes(count));
            let profile = with_curves(&profile, &data);
            assert_eq!(primaries(&profile).is_some(), expected, "{length} {count}");
        }
    }

    #[test]
    fn each_channel_needs_the_srgb_curve() {
        for name in [*b"rTRC", *b"gTRC", *b"bTRC"] {
            let profile = with_tag(&profile!("sRGB-v4.iccp"), name, &GAMMA_OF_2_2);
            assert_eq!(primaries(&profile), None, "{}", name.escape_ascii());
        }
    }

    /// A copy of a profile with the tag `name` in the place of the copyright, which states no colour.
    fn with_name(profile: &[u8], name: [u8; 4]) -> Vec<u8> {
        let mut profile = profile.to_vec();
        let entry = HEADER + 4 + ENTRY * index_of(&profile, *b"cprt");
        profile[entry..entry + 4].copy_from_slice(&name);
        profile
    }

    /// libjxl writes such a tag into each profile it makes.
    #[test]
    fn a_code_of_the_colours_has_to_say_the_same_as_the_primaries_and_curves() {
        let srgb = profile!("sRGB-v4.iccp");
        let display_p3 = profile!("DisplayP3-v4.iccp");
        for (profile, data, expected) in [
            (
                &srgb,
                &b"cicp\0\0\0\0\x01\x0D\0\x01"[..],
                Some(color::Primaries::BT709),
            ),
            (
                &display_p3,
                b"cicp\0\0\0\0\x0C\x0D\0\x01",
                Some(color::Primaries::SMPTE432),
            ),
            // The primaries of the other profile, the curve of PQ, a matrix, and the narrow range.
            (&srgb, b"cicp\0\0\0\0\x0C\x0D\0\x01", None),
            (&display_p3, b"cicp\0\0\0\0\x01\x0D\0\x01", None),
            (&srgb, b"cicp\0\0\0\0\x01\x10\0\x01", None),
            (&srgb, b"cicp\0\0\0\0\x01\x0D\x01\x01", None),
            (&srgb, b"cicp\0\0\0\0\x01\x0D\0\0", None),
            // Cut short, too long, and data of another type.
            (&srgb, b"cicp\0\0\0\0\x01\x0D\0", None),
            (&srgb, b"cicp\0\0\0\0\x01\x0D\0\x01\0", None),
            (&srgb, b"cicp\0\0\0\0", None),
            (&srgb, b"data\0\0\0\0\x01\x0D\0\x01", None),
        ] {
            let profile = with_tag(&with_name(profile, *b"cicp"), *b"cicp", data);
            assert_eq!(primaries(&profile), expected, "{}", data.escape_ascii());
        }
    }

    #[test]
    fn a_tag_that_can_replace_the_primaries_and_curves_makes_a_profile_unknown() {
        for (name, expected) in [
            (b"A2B0", None),
            (b"A2B1", None),
            (b"A2B2", None),
            (b"D2B0", None),
            (b"D2B1", None),
            (b"D2B2", None),
            (b"D2B3", None),
            (b"HAGC", None),
            // The way back to the profile, which no viewer needs to show its colours.
            (b"B2A0", Some(color::Primaries::BT709)),
        ] {
            let profile = with_name(&profile!("sRGB-v4.iccp"), *name);
            assert_eq!(primaries(&profile), expected, "{}", name.escape_ascii());
        }
    }

    #[test]
    fn a_profile_with_a_tag_twice_is_not_recognised() {
        for (name, expected) in [
            (*b"rTRC", None),
            (*b"bXYZ", None),
            // A tag that states no colour.
            (*b"wtpt", Some(color::Primaries::BT709)),
        ] {
            let mut profile = profile!("sRGB-v4.iccp");
            let place = |index| HEADER + 4 + ENTRY * index;
            let entry = place(index_of(&profile, name));
            let copyright = place(index_of(&profile, *b"cprt"));
            profile.copy_within(entry..entry + ENTRY, copyright);
            assert_eq!(primaries(&profile), expected, "{}", name.escape_ascii());
        }
    }

    #[test]
    fn a_profile_with_the_right_code_twice_is_not_recognised() {
        let mut profile = profile!("sRGB-v4.iccp");
        let place = |index| HEADER + 4 + ENTRY * index;
        // The code stands in the place of the white point, which the primaries do not need.
        let entry = place(index_of(&profile, *b"wtpt"));
        profile[entry..entry + 4].copy_from_slice(b"cicp");
        let mut profile = with_tag(&profile, *b"cicp", b"cicp\0\0\0\0\x01\x0D\0\x01");
        assert_eq!(primaries(&profile), Some(color::Primaries::BT709));
        let copyright = place(index_of(&profile, *b"cprt"));
        profile.copy_within(entry..entry + ENTRY, copyright);
        assert_eq!(primaries(&profile), None);
    }

    #[test]
    fn a_profile_is_read_up_to_its_first_mebibyte() {
        let curve = table(&table_of_1024());
        for (end, expected) in [
            (1 << 20, Some(color::Primaries::BT709)),
            ((1 << 20) + 1, None),
        ] {
            let mut profile = profile!("sRGB-v4.iccp");
            profile.resize(end - curve.len(), 0);
            assert_eq!(primaries(&with_tag(&profile, *b"rTRC", &curve)), expected);
        }
    }

    #[test]
    fn only_a_profile_from_rgb_to_xyz_is_read() {
        for (at, other) in [
            (16, b"GRAY"),
            (16, b"CMYK"),
            (20, b"Lab "),
            (36, b"\0\0\0\0"),
        ] {
            let mut profile = profile!("sRGB-v4.iccp");
            profile[at..at + 4].copy_from_slice(other);
            assert_eq!(primaries(&profile), None, "{}", other.escape_ascii());
        }
    }

    #[test]
    fn bytes_that_state_no_colour_can_differ() {
        let mut profile = profile!("sRGB-v4.iccp");
        profile.push(0);
        let profile = with_tag(&profile, *b"cprt", b"text\0\0\0\0another licence\0");
        assert_eq!(primaries(&profile), Some(color::Primaries::BT709));
    }

    #[test]
    fn a_profile_cut_anywhere_is_not_recognised() {
        for profile in [profile!("sRGB-v4.iccp"), profile!("sRGB-v2-magic.iccp")] {
            for length in 0..profile.len() {
                assert_eq!(primaries(&profile[..length]), None, "{length} bytes");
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
