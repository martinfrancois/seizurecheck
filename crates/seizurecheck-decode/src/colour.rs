//! From a file's colour tags to the colour description of its frames.
//!
//! A tag the analysis core has a description for is taken as stated. A missing tag is filled in
//! by the rule of `docs/architecture/analysis-model.md`, and [`ColourTags`] records which
//! properties the file stated. A tag for something the core cannot describe is refused by name:
//! analysing wide-gamut or linear-light content as BT.709 video would give a verdict about
//! another picture. Why: `docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md`.

use std::fmt;

use ffmpeg_next::color;
use seizurecheck_core::colour::{ColourDescription, Matrix, PngGamma, Primaries, Range, Transfer};

use crate::error::{ColourProperty, DecodeError};
use crate::info::AvcIntraSet;

/// The picture height of standard-definition video of the 625-line television systems.
///
/// The rule for missing tags, which
/// `docs/adr/0042-photometric-model-per-standard-and-content-type.md` set, uses it twice: a
/// Y'CbCr file without a matrix tag is read with the BT.601 matrix up to this height and with
/// BT.709 above it, and a file of exactly this height that states neither primaries nor a
/// matrix has the primaries of the 625-line systems.
const LINES_OF_625_SYSTEMS: u32 = 576;

/// The colour properties a file states. `None` means the file says nothing about the property,
/// and the frames carry the value the rule for missing tags fills in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColourTags {
    /// The stated primaries.
    pub primaries: Option<Primaries>,
    /// The stated transfer function.
    pub transfer: Option<Transfer>,
    /// The stated matrix. A file that stores R'G'B' states the identity matrix by doing so.
    pub matrix: Option<Matrix>,
    /// The stated range.
    pub range: Option<Range>,
}

/// Whose rule fills in the colour properties a file does not state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Medium {
    /// A video is taken for television where it holds Y'CbCr.
    Video,
    /// An animated image is sRGB however its samples are stored. Why:
    /// `docs/adr/0562-an-animated-image-without-colour-tags-is-read-as-srgb.md`.
    Image,
}

/// What the three components of a pixel format are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Components {
    /// R', G' and B'.
    Rgb,
    /// Y', Cb and Cr.
    YCbCr,
    /// One component without colour.
    Grey,
}

/// A colour tag as a file stores it: one of FFmpeg's enumerators, or a number that is none.
/// Some formats store the number in a whole byte, and nothing stops a file from using any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tag<T> {
    Named(T),
    Number(i32),
}

/// The four colour tags of a frame, as FFmpeg reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tags {
    pub(crate) primaries: Tag<color::Primaries>,
    pub(crate) transfer: Tag<color::TransferCharacteristic>,
    pub(crate) space: Tag<color::Space>,
    pub(crate) range: Tag<color::Range>,
}

impl Tags {
    /// No tag stated.
    pub(crate) const NONE: Self = Self {
        primaries: Tag::Named(color::Primaries::Unspecified),
        transfer: Tag::Named(color::TransferCharacteristic::Unspecified),
        space: Tag::Named(color::Space::Unspecified),
        range: Tag::Named(color::Range::Unspecified),
    };
}

/// The tags of an AVC-Intra stream whose sequence parameter set states the full range, as such sets
/// do although the picture has the narrow range: the range is the one of the container. The others
/// are those of the frames, or of the container where FFmpeg supplied the set. An error is the reason why
/// the file gets no verdict. FFmpeg writes the full range of the set into the container of a copy, so
/// there it does not show the range of the picture. Why:
/// `docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md` and
/// `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.
pub(crate) fn tags_of_avc_intra(
    set: AvcIntraSet,
    frames: Tags,
    container: Option<Tags>,
) -> Result<Tags, String> {
    let container = container.unwrap_or(Tags::NONE);
    if container.range == Tag::Named(color::Range::JPEG) {
        let stream = match set {
            AvcIntraSet::SuppliedByFfmpeg => {
                "the AVC-Intra stream carries no parameter sets of its own. FFmpeg decodes such a \
                 stream with a set it supplies itself and writes the full range of that set into \
                 copies"
            }
            AvcIntraSet::OfTheStream => {
                "so does the parameter set of the AVC-Intra stream, as such sets do although the \
                 picture has the narrow range. FFmpeg writes that range into copies"
            }
        };
        return Err(format!(
            "the container states the full range, and {stream}, so the container does not show \
             which range the picture has. Check the recording the file was copied from. Where the \
             picture has the narrow range, as AVC-Intra has as a rule, state that in the container"
        ));
    }
    Ok(match set {
        AvcIntraSet::SuppliedByFfmpeg => container,
        AvcIntraSet::OfTheStream => Tags {
            range: container.range,
            ..frames
        },
    })
}

/// How a tag number without an enumerator is written in a message.
fn number_text(number: i32) -> String {
    format!("number {number}")
}

/// A tag in words: FFmpeg's name for it, its number, or that the file does not state it.
fn shown<T: Copy + PartialEq + fmt::Debug>(
    tag: Tag<T>,
    unspecified: T,
    name: impl Fn(T) -> Option<&'static str>,
) -> String {
    match tag {
        Tag::Named(enumerator) if enumerator == unspecified => "not stated".to_owned(),
        Tag::Named(enumerator) => tag_name(name(enumerator), enumerator),
        Tag::Number(number) => number_text(number),
    }
}

impl fmt::Display for Tags {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "primaries {}, transfer function {}, matrix {}, range {}",
            shown(self.primaries, color::Primaries::Unspecified, |tag| tag
                .name()),
            shown(
                self.transfer,
                color::TransferCharacteristic::Unspecified,
                |tag| tag.name()
            ),
            shown(self.space, color::Space::Unspecified, |tag| tag.name()),
            shown(self.range, color::Range::Unspecified, |tag| range_of(tag)
                .map(range_name)),
        )
    }
}

impl Tags {
    /// Whether `other` leaves the same properties unstated.
    pub(crate) fn state_the_properties_of(self, other: Self) -> bool {
        let stated = |tags: Self| {
            [
                tags.primaries != Tag::Named(color::Primaries::Unspecified),
                tags.transfer != Tag::Named(color::TransferCharacteristic::Unspecified),
                tags.space != Tag::Named(color::Space::Unspecified),
                tags.range != Tag::Named(color::Range::Unspecified),
            ]
        };
        stated(self) == stated(other)
    }
}

/// The enumerator of a tag. A number without one is refused as that number.
fn named<T>(property: ColourProperty, tag: Tag<T>) -> Result<T, DecodeError> {
    match tag {
        Tag::Named(enumerator) => Ok(enumerator),
        Tag::Number(number) => Err(unsupported(property, number_text(number))),
    }
}

/// FFmpeg's name for a tag value, or the name of the enumerator when FFmpeg has none.
fn tag_name(name: Option<&'static str>, enumerator: impl fmt::Debug) -> String {
    name.map_or_else(|| format!("{enumerator:?}"), str::to_owned)
}

fn unsupported(property: ColourProperty, tag: String) -> DecodeError {
    DecodeError::UnsupportedColour { property, tag }
}

/// The stated Y'CbCr matrix.
fn stated_matrix(space: Tag<color::Space>) -> Result<Option<Matrix>, DecodeError> {
    use color::Space;
    match named(ColourProperty::Matrix, space)? {
        Space::Unspecified => Ok(None),
        Space::FCC => Ok(Some(Matrix::Fcc)),
        Space::YCGCO => Ok(Some(Matrix::Ycgco)),
        Space::BT709 => Ok(Some(Matrix::Bt709)),
        Space::BT470BG | Space::SMPTE170M => Ok(Some(Matrix::Bt601)),
        Space::BT2020NCL => Ok(Some(Matrix::Bt2020NonConstant)),
        Space::BT2020CL => Ok(Some(Matrix::Bt2020Constant)),
        other => Err(unsupported(
            ColourProperty::Matrix,
            tag_name(other.name(), other),
        )),
    }
}

fn stated_primaries(primaries: Tag<color::Primaries>) -> Result<Option<Primaries>, DecodeError> {
    use color::Primaries as Stated;
    match named(ColourProperty::Primaries, primaries)? {
        Stated::Unspecified => Ok(None),
        Stated::BT709 => Ok(Some(Primaries::Bt709)),
        // SMPTE 240M has the primaries of SMPTE 170M.
        Stated::SMPTE170M | Stated::SMPTE240M => Ok(Some(Primaries::Bt601Line525)),
        Stated::BT470BG => Ok(Some(Primaries::Bt601Line625)),
        Stated::BT2020 => Ok(Some(Primaries::Bt2020)),
        // Only the primaries change; transfer and matrix remain independent tags.
        // See docs/adr/0249-map-smpte432-to-p3-d65.md.
        Stated::SMPTE432 => Ok(Some(Primaries::P3D65)),
        Stated::SMPTE431 => Ok(Some(Primaries::P3Cinema)),
        other => Err(unsupported(
            ColourProperty::Primaries,
            tag_name(other.name(), other),
        )),
    }
}

fn stated_transfer(
    transfer: Tag<color::TransferCharacteristic>,
) -> Result<Option<Transfer>, DecodeError> {
    use color::TransferCharacteristic as Stated;
    match named(ColourProperty::TransferFunction, transfer)? {
        Stated::Unspecified => Ok(None),
        // The standard-dynamic-range television systems. All are made for the same display.
        Stated::BT709
        | Stated::SMPTE170M
        | Stated::SMPTE240M
        | Stated::BT2020_10
        | Stated::BT2020_12 => Ok(Some(Transfer::SdrVideo)),
        // FFmpeg gives this code to a PNG whose gAMA chunk states 1 / 2.2 as well. Grouping it
        // with television would measure its middle greys darker than the display it states.
        Stated::GAMMA22 => Ok(Some(Transfer::Gamma22)),
        // A player that follows the tag shows a 2.8 power, which counts transitions among the
        // light greys that a television does not. The command measures the television as well,
        // see docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md
        Stated::GAMMA28 => Ok(Some(Transfer::Gamma28)),
        Stated::IEC61966_2_1 => Ok(Some(Transfer::Srgb)),
        Stated::SMPTE2084 => Ok(Some(Transfer::Pq)),
        Stated::ARIB_STD_B67 => Ok(Some(Transfer::Hlg)),
        other => Err(unsupported(
            ColourProperty::TransferFunction,
            tag_name(other.name(), other),
        )),
    }
}

/// The SDR display group alone does not identify the curve needed to invert matrix 10.
fn constant_luminance_transfer(
    transfer: Tag<color::TransferCharacteristic>,
) -> Result<(), DecodeError> {
    use color::TransferCharacteristic as Stated;
    if matches!(
        transfer,
        Tag::Named(Stated::BT709 | Stated::SMPTE170M | Stated::BT2020_10 | Stated::BT2020_12)
    ) {
        return Ok(());
    }
    Err(DecodeError::UnsupportedConstantLuminanceTransfer {
        tag: shown(transfer, Stated::Unspecified, |tag| tag.name()),
    })
}

fn stated_range(range: Tag<color::Range>) -> Result<Option<Range>, DecodeError> {
    Ok(range_of(named(ColourProperty::Range, range)?))
}

/// How a range is written in a message.
fn range_name(range: Range) -> &'static str {
    match range {
        Range::Narrow => "narrow",
        Range::Full => "full",
    }
}

/// The range a tag stands for, or `None` when it states none.
fn range_of(tag: color::Range) -> Option<Range> {
    match tag {
        color::Range::Unspecified => None,
        color::Range::MPEG => Some(Range::Narrow),
        color::Range::JPEG => Some(Range::Full),
    }
}

/// The primaries of a Y'CbCr file that states none: the ones of the system its matrix belongs
/// to, except FCC and `YCgCo`, which require stated primaries. A file that states no matrix
/// either is taken for the system its height suggests.
fn primaries_when_unstated(
    space: Tag<color::Space>,
    matrix: Matrix,
    height: u32,
) -> Result<Primaries, DecodeError> {
    Ok(match (matrix, space) {
        // FCC does not establish a supported primary set. Never substitute BT.601 here.
        // See docs/adr/0260-fcc-is-an-independent-matrix-with-stated-primaries.md.
        (Matrix::Fcc, _) => {
            return Err(unsupported(
                ColourProperty::Primaries,
                "not stated for the FCC matrix".to_owned(),
            ));
        }
        (Matrix::Ycgco, _) => {
            return Err(unsupported(
                ColourProperty::Primaries,
                "not stated for the YCgCo matrix".to_owned(),
            ));
        }
        (Matrix::Bt709 | Matrix::Identity, _) => Primaries::Bt709,
        (Matrix::Bt2020NonConstant | Matrix::Bt2020Constant, _) => Primaries::Bt2020,
        (Matrix::Bt601, Tag::Named(color::Space::BT470BG)) => Primaries::Bt601Line625,
        (Matrix::Bt601, Tag::Named(color::Space::SMPTE170M)) => Primaries::Bt601Line525,
        (Matrix::Bt601, _) if height == LINES_OF_625_SYSTEMS => Primaries::Bt601Line625,
        (Matrix::Bt601, _) => Primaries::Bt601Line525,
    })
}

/// The colour description of frames with these tags, and what the file stated of it.
///
/// A grey format whose matrix tag is the identity, as PNG files have it, comes back with the
/// identity matrix: its one component is R', G' and B' at once.
pub(crate) fn describe(
    components: Components,
    tags: Tags,
    height: u32,
    medium: Medium,
) -> Result<(ColourDescription, ColourTags), DecodeError> {
    let rgb = components == Components::Rgb
        || (components == Components::Grey && tags.space == Tag::Named(color::Space::RGB));
    let stated_matrix = if rgb {
        Some(Matrix::Identity)
    } else {
        stated_matrix(tags.space)?
    };
    let image = medium == Medium::Image;
    let matrix = stated_matrix.unwrap_or(if height > LINES_OF_625_SYSTEMS && !image {
        Matrix::Bt709
    } else {
        Matrix::Bt601
    });
    if matrix == Matrix::Bt2020Constant {
        constant_luminance_transfer(tags.transfer)?;
    }
    let tagged = ColourTags {
        primaries: stated_primaries(tags.primaries)?,
        transfer: stated_transfer(tags.transfer)?,
        matrix: stated_matrix,
        range: stated_range(tags.range)?,
    };
    let description = ColourDescription {
        primaries: if let Some(primaries) = tagged.primaries {
            primaries
        } else {
            // The refusals of FCC and YCgCo without primaries hold for images too.
            let primaries = primaries_when_unstated(tags.space, matrix, height)?;
            if image { Primaries::Bt709 } else { primaries }
        },
        transfer: tagged.transfer.unwrap_or(if rgb || image {
            Transfer::Srgb
        } else {
            Transfer::SdrVideo
        }),
        matrix,
        range: tagged.range.unwrap_or(if rgb || image {
            Range::Full
        } else {
            Range::Narrow
        }),
    };
    Ok((description, tagged))
}

/// What else is known of a file when its container's transfer function is compared with the
/// frames'.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TransferContext {
    /// The container is MXF, whose one label for gamma 2.2 and 2.8 FFmpeg reads as gamma 2.2.
    pub(crate) mxf: bool,
    /// The alternative transfer characteristics messages of the stream state HLG, which FFmpeg
    /// puts in place of the BT.2020 curve its parameter sets state.
    pub(crate) hlg_over_bt2020: bool,
}

/// Why a file whose container states other colours than the frames are measured with gets no
/// verdict, or `None` when every property the container states is the one measured. `container`
/// holds the tags the container stated before FFmpeg read into the stream, `frames` those of the
/// first frame, and `description` what [`describe`] made of them. A tag of the container that
/// seizurecheck has no value for differs from every description. The matrix of R'G'B' is never
/// compared, as [`describe`] never reads it. Why:
/// `docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.
pub(crate) fn container_disagreement(
    container: Tags,
    frames: Tags,
    description: ColourDescription,
    context: TransferContext,
) -> Option<String> {
    let mut stated = Vec::new();
    let mut measured = Vec::new();
    let mut compare = |property: ColourProperty, differs: bool, container: String, frames| {
        if differs {
            stated.push(format!("{property} {container}"));
            measured.push(match frames {
                Some(frames) => format!("{property} {frames}"),
                None => format!("no {property}"),
            });
        }
    };
    let primaries = color::Primaries::Unspecified;
    compare(
        ColourProperty::Primaries,
        differs(
            container.primaries,
            primaries,
            stated_primaries,
            description.primaries,
        ),
        shown(container.primaries, primaries, |tag| tag.name()),
        stated_text(frames.primaries, primaries, |tag| tag.name()),
    );
    let transfer = color::TransferCharacteristic::Unspecified;
    compare(
        ColourProperty::TransferFunction,
        transfer_differs(container.transfer, frames.transfer, description, context),
        shown(container.transfer, transfer, |tag| tag.name()),
        stated_text(frames.transfer, transfer, |tag| tag.name()),
    );
    let space = color::Space::Unspecified;
    compare(
        ColourProperty::Matrix,
        description.matrix != Matrix::Identity
            && differs(container.space, space, stated_matrix, description.matrix),
        shown(container.space, space, |tag| tag.name()),
        stated_text(frames.space, space, |tag| tag.name()),
    );
    let range = color::Range::Unspecified;
    let range_text = |tag: color::Range| range_of(tag).map(range_name);
    compare(
        ColourProperty::Range,
        differs(container.range, range, stated_range, description.range),
        shown(container.range, range, range_text),
        stated_text(frames.range, range, range_text),
    );
    (!stated.is_empty()).then(|| {
        format!(
            "the container states the colours with {} and the stream with {}, and players differ \
             in which of the two they show. Give the container and the stream the same colour tags",
            stated.join(", "),
            measured.join(", ")
        )
    })
}

/// Whether the container states `tag` and its value is not `measured`. A tag seizurecheck has no
/// value for counts as another value.
fn differs<T: Copy + PartialEq, U: Copy + PartialEq>(
    tag: Tag<T>,
    unspecified: T,
    read: fn(Tag<T>) -> Result<Option<U>, DecodeError>,
    measured: U,
) -> bool {
    tag != Tag::Named(unspecified) && !matches!(read(tag), Ok(Some(value)) if value == measured)
}

/// Whether the container states another transfer function than the one the frames are measured
/// with. Three cases agree although their tags differ.
fn transfer_differs(
    container: Tag<color::TransferCharacteristic>,
    frames: Tag<color::TransferCharacteristic>,
    description: ColourDescription,
    context: TransferContext,
) -> bool {
    use color::TransferCharacteristic as Stated;
    let gamma = |tag| matches!(tag, Tag::Named(Stated::GAMMA22 | Stated::GAMMA28));
    // An HLG stream whose alternative transfer characteristics messages state HLG states the
    // BT.2020 curve in its parameter sets so that a display without HLG still shows a picture,
    // and its container keeps that curve. See
    // docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md
    let hlg_fallback = context.hlg_over_bt2020
        && description.transfer == Transfer::Hlg
        && matches!(container, Tag::Named(Stated::BT2020_10 | Stated::BT2020_12));
    // MXF has one label for both gammas (`ff_mxf_color_trc_uls` in `libavformat/mxf.c`).
    let one_label = context.mxf && gamma(container) && gamma(frames);
    // Matrix 10 needs the curve itself, not its group. See
    // docs/adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md
    let no_reconstruction = description.matrix == Matrix::Bt2020Constant
        && container != Tag::Named(Stated::Unspecified)
        && constant_luminance_transfer(container).is_err();
    !hlg_fallback
        && !one_label
        && (no_reconstruction
            || differs(
                container,
                Stated::Unspecified,
                stated_transfer,
                description.transfer,
            ))
}

/// A frame's tag in words, or `None` when the frame carries none.
fn stated_text<T: Copy + PartialEq + fmt::Debug>(
    tag: Tag<T>,
    unspecified: T,
    name: impl Fn(T) -> Option<&'static str>,
) -> Option<String> {
    (tag != Tag::Named(unspecified)).then(|| shown(tag, unspecified, name))
}

/// Gives the frames of a PNG that states `gamma` the transfer function of that gamma, which the
/// file states, in `description` and `tagged`. Returns the transfer function FFmpeg's tag named
/// for the value before, or `None` where it named none. Why:
/// `docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md`.
pub(crate) fn with_png_gamma(
    gamma: PngGamma,
    description: &mut ColourDescription,
    tagged: &mut ColourTags,
) -> Option<Transfer> {
    description.transfer = Transfer::PngGamma(gamma);
    tagged.transfer.replace(Transfer::PngGamma(gamma))
}

/// Whether a grey picture is R', G' and B' at once: [`describe`] gives it the identity matrix
/// when its tags say so.
pub(crate) fn grey_is_rgb(components: Components, description: ColourDescription) -> bool {
    components == Components::Grey && description.matrix == Matrix::Identity
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNTAGGED: Tags = Tags::NONE;

    const NOTHING_STATED: ColourTags = ColourTags {
        primaries: None,
        transfer: None,
        matrix: None,
        range: None,
    };

    const BT709: Tags = Tags {
        primaries: Tag::Named(color::Primaries::BT709),
        transfer: Tag::Named(color::TransferCharacteristic::BT709),
        space: Tag::Named(color::Space::BT709),
        range: Tag::Named(color::Range::MPEG),
    };

    #[test]
    fn tags_state_the_same_properties_where_none_is_open_in_one_alone() {
        let ntsc = Tags {
            primaries: Tag::Named(color::Primaries::SMPTE170M),
            transfer: Tag::Named(color::TransferCharacteristic::SMPTE170M),
            space: Tag::Named(color::Space::SMPTE170M),
            range: Tag::Named(color::Range::MPEG),
        };
        assert!(ntsc.state_the_properties_of(BT709));
        assert!(UNTAGGED.state_the_properties_of(UNTAGGED));
        for open in [
            Tags {
                primaries: UNTAGGED.primaries,
                ..ntsc
            },
            Tags {
                transfer: UNTAGGED.transfer,
                ..ntsc
            },
            Tags {
                space: UNTAGGED.space,
                ..ntsc
            },
            Tags {
                range: UNTAGGED.range,
                ..ntsc
            },
        ] {
            assert!(!open.state_the_properties_of(BT709), "{open}");
            assert!(!BT709.state_the_properties_of(open), "{open}");
        }
    }

    /// Why a file whose container states `container` and whose first frame carries `frames` gets
    /// no verdict, if it gets none.
    fn disagreement(components: Components, container: Tags, frames: Tags) -> Option<String> {
        let (description, _) = describe(components, frames, 1080).unwrap();
        container_disagreement(container, frames, description, TransferContext::default())
    }

    /// The description of a video.
    fn describe(
        components: Components,
        tags: Tags,
        height: u32,
    ) -> Result<(ColourDescription, ColourTags), DecodeError> {
        super::describe(components, tags, height, Medium::Video)
    }

    #[test]
    fn a_container_that_states_nothing_or_the_frames_tags_agrees() {
        assert_eq!(disagreement(Components::YCbCr, UNTAGGED, BT709), None);
        assert_eq!(disagreement(Components::YCbCr, BT709, BT709), None);
        // The frames carry no tags and are measured as BT.709 by their height of 1,080 lines.
        assert_eq!(disagreement(Components::YCbCr, BT709, UNTAGGED), None);
    }

    #[test]
    fn two_codes_of_the_television_curves_agree() {
        let smpte170m = Tags {
            transfer: Tag::Named(color::TransferCharacteristic::SMPTE170M),
            ..BT709
        };
        assert_eq!(disagreement(Components::YCbCr, BT709, smpte170m), None);
        assert_eq!(disagreement(Components::YCbCr, smpte170m, BT709), None);
    }

    #[test]
    fn each_property_the_container_states_otherwise_is_named() {
        let other = Tags {
            primaries: Tag::Named(color::Primaries::BT2020),
            transfer: Tag::Named(color::TransferCharacteristic::IEC61966_2_1),
            space: Tag::Named(color::Space::BT470BG),
            range: Tag::Named(color::Range::JPEG),
        };
        assert_eq!(
            disagreement(Components::YCbCr, other, BT709).as_deref(),
            Some(
                "the container states the colours with primaries bt2020, transfer function \
                 iec61966-2-1, matrix bt470bg, range full and the stream with primaries bt709, \
                 transfer function bt709, matrix bt709, range narrow, and players differ in which \
                 of the two they show. Give the container and the stream the same colour tags"
            )
        );
    }

    #[test]
    fn a_container_tag_the_frames_do_not_carry_is_named_against_the_one_measured() {
        // FFmpeg's HEVC decoder clears a tag its parameter sets do not state, so the frames
        // carry none, and the frames are measured with the SDR television curve.
        let pq = Tags {
            transfer: Tag::Named(color::TransferCharacteristic::SMPTE2084),
            ..UNTAGGED
        };
        assert_eq!(
            disagreement(Components::YCbCr, pq, UNTAGGED).as_deref(),
            Some(
                "the container states the colours with transfer function smpte2084 and the \
                 stream with no transfer function, and players differ in which of the two they \
                 show. Give the container and the stream the same colour tags"
            )
        );
    }

    #[test]
    fn a_container_tag_without_a_value_differs_from_every_description() {
        let number = Tags {
            primaries: Tag::Number(200),
            ..BT709
        };
        assert!(
            disagreement(Components::YCbCr, number, BT709)
                .is_some_and(|reason| reason.contains("primaries number 200"))
        );
    }

    #[test]
    fn the_bt2020_curve_agrees_with_the_hlg_of_an_alternative_transfer_message() {
        let transfer = |transfer| Tags {
            transfer: Tag::Named(transfer),
            ..BT709
        };
        let hlg = transfer(color::TransferCharacteristic::ARIB_STD_B67);
        let (description, _) = describe(Components::YCbCr, hlg, 1080).unwrap();
        let message = TransferContext {
            hlg_over_bt2020: true,
            ..TransferContext::default()
        };
        for sdr in [
            color::TransferCharacteristic::BT2020_10,
            color::TransferCharacteristic::BT2020_12,
        ] {
            assert_eq!(
                container_disagreement(transfer(sdr), hlg, description, message),
                None
            );
            // HLG in the parameter sets, with or without a message, has no BT.2020 curve beside
            // it.
            assert!(disagreement(Components::YCbCr, transfer(sdr), hlg).is_some());
        }
        assert!(container_disagreement(BT709, hlg, description, message).is_some());
        assert!(disagreement(Components::YCbCr, hlg, BT709).is_some());
    }

    #[test]
    fn the_one_mxf_label_of_both_gammas_agrees_with_either() {
        let transfer = |transfer| Tags {
            transfer: Tag::Named(transfer),
            ..BT709
        };
        let gamma22 = transfer(color::TransferCharacteristic::GAMMA22);
        let gamma28 = transfer(color::TransferCharacteristic::GAMMA28);
        let (description, _) = describe(Components::YCbCr, gamma28, 1080).unwrap();
        let mxf = TransferContext {
            mxf: true,
            ..TransferContext::default()
        };
        assert_eq!(
            container_disagreement(gamma22, gamma28, description, mxf),
            None
        );
        assert!(
            container_disagreement(gamma22, gamma28, description, TransferContext::default())
                .is_some()
        );
    }

    #[test]
    fn constant_luminance_needs_the_container_to_state_a_curve_it_can_be_undone_with() {
        let frames = Tags {
            space: Tag::Named(color::Space::BT2020CL),
            ..BT709
        };
        let container = Tags {
            transfer: Tag::Named(color::TransferCharacteristic::SMPTE240M),
            ..frames
        };
        assert!(
            disagreement(Components::YCbCr, container, frames)
                .is_some_and(|reason| reason.contains("transfer function smpte240m"))
        );
        let bt2020 = Tags {
            transfer: Tag::Named(color::TransferCharacteristic::BT2020_10),
            ..frames
        };
        assert_eq!(disagreement(Components::YCbCr, bt2020, frames), None);
    }

    #[test]
    fn the_matrix_of_rgb_is_not_compared() {
        let rgb_frames = Tags {
            space: Tag::Named(color::Space::RGB),
            ..BT709
        };
        assert_eq!(disagreement(Components::Rgb, BT709, rgb_frames), None);
    }

    #[test]
    fn untagged_ycbcr_of_576_lines_is_bt601_video_of_the_625_line_system() {
        let (description, tagged) = describe(Components::YCbCr, UNTAGGED, 576).unwrap();
        assert_eq!(
            description,
            ColourDescription {
                primaries: Primaries::Bt601Line625,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt601,
                range: Range::Narrow,
            }
        );
        assert_eq!(tagged, NOTHING_STATED);
    }

    #[test]
    fn untagged_ycbcr_of_577_lines_is_bt709_video() {
        let (description, tagged) = describe(Components::YCbCr, UNTAGGED, 577).unwrap();
        assert_eq!(
            description,
            ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            }
        );
        assert_eq!(tagged, NOTHING_STATED);
    }

    #[test]
    fn untagged_ycbcr_below_576_lines_has_the_primaries_of_the_525_line_system() {
        for height in [1, 480, 575] {
            let (description, _) = describe(Components::YCbCr, UNTAGGED, height).unwrap();
            assert_eq!(description.matrix, Matrix::Bt601, "{height} lines");
            assert_eq!(
                description.primaries,
                Primaries::Bt601Line525,
                "{height} lines"
            );
        }
    }

    #[test]
    fn untagged_rgb_is_full_range_srgb_and_states_its_matrix() {
        let (description, tagged) = describe(Components::Rgb, UNTAGGED, 1080).unwrap();
        assert_eq!(
            description,
            ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            }
        );
        assert_eq!(
            tagged,
            ColourTags {
                matrix: Some(Matrix::Identity),
                ..NOTHING_STATED
            }
        );
    }

    #[test]
    fn an_untagged_image_is_srgb_at_any_height_and_stated_tags_stay() {
        for height in [8, 576, 577, 2160] {
            let (description, tagged) =
                super::describe(Components::YCbCr, UNTAGGED, height, Medium::Image).unwrap();
            assert_eq!(
                description,
                ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::Srgb,
                    matrix: Matrix::Bt601,
                    range: Range::Full,
                },
                "{height} lines"
            );
            assert_eq!(tagged, NOTHING_STATED);
        }
        // FFmpeg gives the pictures of a lossy WebP this matrix and range.
        let webp = Tags {
            space: Tag::Named(color::Space::BT470BG),
            range: Tag::Named(color::Range::MPEG),
            ..UNTAGGED
        };
        let (description, _) = super::describe(Components::YCbCr, webp, 8, Medium::Image).unwrap();
        assert_eq!(
            description,
            ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Bt601,
                range: Range::Narrow,
            }
        );
        let (description, _) = super::describe(Components::YCbCr, BT709, 8, Medium::Image).unwrap();
        assert_eq!(description.transfer, Transfer::SdrVideo);
        assert_eq!(description.matrix, Matrix::Bt709);
        // A stated matrix does not change what the missing primaries are.
        let bt2020 = Tags {
            space: Tag::Named(color::Space::BT2020NCL),
            ..UNTAGGED
        };
        let (description, _) =
            super::describe(Components::YCbCr, bt2020, 8, Medium::Image).unwrap();
        assert_eq!(description.primaries, Primaries::Bt709);
        assert_eq!(description.matrix, Matrix::Bt2020NonConstant);
    }

    #[test]
    fn an_image_with_a_matrix_that_requires_primaries_is_refused_without_them() {
        for space in [color::Space::FCC, color::Space::YCGCO] {
            let tags = Tags {
                space: Tag::Named(space),
                ..UNTAGGED
            };
            assert!(
                super::describe(Components::YCbCr, tags, 8, Medium::Image).is_err(),
                "{space:?}"
            );
        }
    }

    #[test]
    fn rgb_keeps_the_identity_matrix_whatever_the_matrix_tag_says() {
        for space in [color::Space::BT709, color::Space::YCGCO] {
            let tags = Tags {
                space: Tag::Named(space),
                ..UNTAGGED
            };
            let (description, tagged) = describe(Components::Rgb, tags, 8).unwrap();
            assert_eq!(description.matrix, Matrix::Identity);
            assert_eq!(tagged.matrix, Some(Matrix::Identity));
        }
    }

    #[test]
    fn grey_with_the_identity_matrix_is_rgb_and_grey_without_is_ycbcr() {
        let png = Tags {
            space: Tag::Named(color::Space::RGB),
            range: Tag::Named(color::Range::JPEG),
            ..UNTAGGED
        };
        let (description, _) = describe(Components::Grey, png, 8).unwrap();
        assert_eq!(description.matrix, Matrix::Identity);
        assert_eq!(description.transfer, Transfer::Srgb);
        assert_eq!(description.range, Range::Full);

        let (description, _) = describe(Components::Grey, UNTAGGED, 8).unwrap();
        assert_eq!(description.matrix, Matrix::Bt601);
        assert_eq!(description.transfer, Transfer::SdrVideo);
        assert_eq!(description.range, Range::Narrow);
    }

    #[test]
    fn ycbcr_with_the_identity_matrix_is_refused() {
        let tags = Tags {
            space: Tag::Named(color::Space::RGB),
            ..UNTAGGED
        };
        assert_eq!(
            describe(Components::YCbCr, tags, 8),
            Err(DecodeError::UnsupportedColour {
                property: ColourProperty::Matrix,
                tag: "gbr".to_owned(),
            })
        );
    }

    #[test]
    fn every_supported_matrix_tag_has_its_matrix_and_its_primaries() {
        let cases = [
            (color::Space::BT709, Matrix::Bt709, Primaries::Bt709),
            (
                color::Space::BT470BG,
                Matrix::Bt601,
                Primaries::Bt601Line625,
            ),
            (
                color::Space::SMPTE170M,
                Matrix::Bt601,
                Primaries::Bt601Line525,
            ),
            (
                color::Space::BT2020NCL,
                Matrix::Bt2020NonConstant,
                Primaries::Bt2020,
            ),
        ];
        for (space, matrix, primaries) in cases {
            let tags = Tags {
                space: Tag::Named(space),
                ..UNTAGGED
            };
            // 2,160 lines: the tag decides, not the height.
            let (description, tagged) = describe(Components::YCbCr, tags, 2160).unwrap();
            assert_eq!(description.matrix, matrix, "{space:?}");
            assert_eq!(tagged.matrix, Some(matrix), "{space:?}");
            assert_eq!(description.primaries, primaries, "{space:?}");
            assert_eq!(tagged.primaries, None, "{space:?}");
        }
    }

    #[test]
    fn every_supported_primaries_tag_is_taken_as_stated() {
        let cases = [
            (color::Primaries::BT709, Primaries::Bt709),
            (color::Primaries::SMPTE170M, Primaries::Bt601Line525),
            (color::Primaries::SMPTE240M, Primaries::Bt601Line525),
            (color::Primaries::BT470BG, Primaries::Bt601Line625),
            (color::Primaries::BT2020, Primaries::Bt2020),
            (color::Primaries::SMPTE432, Primaries::P3D65),
            (color::Primaries::SMPTE431, Primaries::P3Cinema),
        ];
        for (tag, primaries) in cases {
            let tags = Tags {
                primaries: Tag::Named(tag),
                ..UNTAGGED
            };
            let (description, tagged) = describe(Components::YCbCr, tags, 1080).unwrap();
            assert_eq!(description.primaries, primaries, "{tag:?}");
            assert_eq!(tagged.primaries, Some(primaries), "{tag:?}");
        }
    }

    #[test]
    fn cinema_white_p3_does_not_choose_transfer_matrix_or_range() {
        for (transfer_tag, transfer) in [
            (color::TransferCharacteristic::BT709, Transfer::SdrVideo),
            (color::TransferCharacteristic::GAMMA22, Transfer::Gamma22),
            (color::TransferCharacteristic::IEC61966_2_1, Transfer::Srgb),
            (color::TransferCharacteristic::SMPTE2084, Transfer::Pq),
            (color::TransferCharacteristic::ARIB_STD_B67, Transfer::Hlg),
        ] {
            for (space, matrix) in [
                (color::Space::BT709, Matrix::Bt709),
                (color::Space::BT470BG, Matrix::Bt601),
                (color::Space::BT2020NCL, Matrix::Bt2020NonConstant),
                (color::Space::FCC, Matrix::Fcc),
                (color::Space::YCGCO, Matrix::Ycgco),
            ] {
                for (range_tag, range) in [
                    (color::Range::MPEG, Range::Narrow),
                    (color::Range::JPEG, Range::Full),
                ] {
                    let tags = Tags {
                        primaries: Tag::Named(color::Primaries::SMPTE431),
                        transfer: Tag::Named(transfer_tag),
                        space: Tag::Named(space),
                        range: Tag::Named(range_tag),
                    };
                    for components in [Components::YCbCr, Components::Rgb] {
                        let expected_matrix = if components == Components::Rgb {
                            Matrix::Identity
                        } else {
                            matrix
                        };
                        let (description, tagged) = describe(components, tags, 1080).unwrap();
                        assert_eq!(
                            description,
                            ColourDescription {
                                primaries: Primaries::P3Cinema,
                                transfer,
                                matrix: expected_matrix,
                                range,
                            }
                        );
                        assert_eq!(
                            tagged,
                            ColourTags {
                                primaries: Some(Primaries::P3Cinema),
                                transfer: Some(transfer),
                                matrix: Some(expected_matrix),
                                range: Some(range),
                            }
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_supported_transfer_tag_is_taken_as_stated() {
        use color::TransferCharacteristic as Stated;
        let cases = [
            (Stated::BT709, Transfer::SdrVideo),
            (Stated::SMPTE170M, Transfer::SdrVideo),
            (Stated::SMPTE240M, Transfer::SdrVideo),
            (Stated::GAMMA22, Transfer::Gamma22),
            (Stated::GAMMA28, Transfer::Gamma28),
            (Stated::BT2020_10, Transfer::SdrVideo),
            (Stated::BT2020_12, Transfer::SdrVideo),
            (Stated::IEC61966_2_1, Transfer::Srgb),
            (Stated::SMPTE2084, Transfer::Pq),
            (Stated::ARIB_STD_B67, Transfer::Hlg),
        ];
        for (tag, transfer) in cases {
            let tags = Tags {
                transfer: Tag::Named(tag),
                ..UNTAGGED
            };
            let (description, tagged) = describe(Components::YCbCr, tags, 1080).unwrap();
            assert_eq!(description.transfer, transfer, "{tag:?}");
            assert_eq!(tagged.transfer, Some(transfer), "{tag:?}");
        }
    }

    #[test]
    fn fcc_keeps_supported_primaries_and_the_existing_transfer_and_range_defaults() {
        for (tag, primaries) in [
            (color::Primaries::BT709, Primaries::Bt709),
            (color::Primaries::BT470BG, Primaries::Bt601Line625),
            (color::Primaries::SMPTE170M, Primaries::Bt601Line525),
            (color::Primaries::BT2020, Primaries::Bt2020),
            (color::Primaries::SMPTE432, Primaries::P3D65),
            (color::Primaries::SMPTE431, Primaries::P3Cinema),
        ] {
            let tags = Tags {
                space: Tag::Named(color::Space::FCC),
                primaries: Tag::Named(tag),
                ..UNTAGGED
            };
            let (description, tagged) = describe(Components::YCbCr, tags, 1080).unwrap();
            assert_eq!(
                description,
                ColourDescription {
                    primaries,
                    transfer: Transfer::SdrVideo,
                    matrix: Matrix::Fcc,
                    range: Range::Narrow,
                }
            );
            assert_eq!(
                tagged,
                ColourTags {
                    primaries: Some(primaries),
                    matrix: Some(Matrix::Fcc),
                    ..NOTHING_STATED
                }
            );
        }
    }

    #[test]
    fn ycgco_keeps_supported_primaries_and_the_existing_transfer_and_range_defaults() {
        for (tag, primaries) in [
            (color::Primaries::BT709, Primaries::Bt709),
            (color::Primaries::BT470BG, Primaries::Bt601Line625),
            (color::Primaries::SMPTE170M, Primaries::Bt601Line525),
            (color::Primaries::SMPTE240M, Primaries::Bt601Line525),
            (color::Primaries::BT2020, Primaries::Bt2020),
            (color::Primaries::SMPTE432, Primaries::P3D65),
            (color::Primaries::SMPTE431, Primaries::P3Cinema),
        ] {
            let tags = Tags {
                space: Tag::Named(color::Space::YCGCO),
                primaries: Tag::Named(tag),
                ..UNTAGGED
            };
            let (description, tagged) = describe(Components::YCbCr, tags, 1080).unwrap();
            assert_eq!(
                description,
                ColourDescription {
                    primaries,
                    transfer: Transfer::SdrVideo,
                    matrix: Matrix::Ycgco,
                    range: Range::Narrow,
                }
            );
            assert_eq!(
                tagged,
                ColourTags {
                    primaries: Some(primaries),
                    matrix: Some(Matrix::Ycgco),
                    ..NOTHING_STATED
                }
            );
        }
    }

    #[test]
    fn a_range_tag_is_taken_as_stated_for_both_kinds_of_component() {
        for components in [Components::Rgb, Components::YCbCr] {
            for (tag, range) in [
                (color::Range::MPEG, Range::Narrow),
                (color::Range::JPEG, Range::Full),
            ] {
                let tags = Tags {
                    range: Tag::Named(tag),
                    ..UNTAGGED
                };
                let (description, tagged) = describe(components, tags, 1080).unwrap();
                assert_eq!(description.range, range, "{components:?} {tag:?}");
                assert_eq!(tagged.range, Some(range), "{components:?} {tag:?}");
            }
        }
    }

    #[test]
    fn bt2020_constant_accepts_the_explicit_shared_curve_aliases() {
        use color::TransferCharacteristic as Stated;
        for transfer in [
            Stated::BT709,
            Stated::SMPTE170M,
            Stated::BT2020_10,
            Stated::BT2020_12,
        ] {
            let tags = Tags {
                primaries: Tag::Named(color::Primaries::BT709),
                transfer: Tag::Named(transfer),
                space: Tag::Named(color::Space::BT2020CL),
                range: Tag::Named(color::Range::JPEG),
            };
            let (description, tagged) = describe(Components::YCbCr, tags, 1080)
                .expect("an explicitly supported constant-luminance curve");
            assert_eq!(description.matrix, Matrix::Bt2020Constant);
            assert_eq!(description.primaries, Primaries::Bt709);
            assert_eq!(description.transfer, Transfer::SdrVideo);
            assert_eq!(description.range, Range::Full);
            assert_eq!(tagged.primaries, Some(Primaries::Bt709));
        }
    }

    #[test]
    fn bt2020_constant_missing_primaries_keep_the_bt2020_fallback() {
        let tags = Tags {
            space: Tag::Named(color::Space::BT2020CL),
            transfer: Tag::Named(color::TransferCharacteristic::BT2020_10),
            ..UNTAGGED
        };
        let (description, stated) = describe(Components::YCbCr, tags, 1080).unwrap();
        assert_eq!(description.matrix, Matrix::Bt2020Constant);
        assert_eq!(description.primaries, Primaries::Bt2020);
        assert_eq!(description.range, Range::Narrow);
        assert_eq!(description.transfer, Transfer::SdrVideo);
        assert_eq!(stated.primaries, None);
        assert_eq!(stated.range, None);
        assert_eq!(stated.matrix, Some(Matrix::Bt2020Constant));
        assert_eq!(stated.transfer, Some(Transfer::SdrVideo));
    }

    #[test]
    fn tags_without_a_colour_description_are_refused_by_name() {
        let refused = |tags| describe(Components::YCbCr, tags, 1080).unwrap_err();
        assert_eq!(
            refused(Tags {
                space: Tag::Named(color::Space::ICTCP),
                ..UNTAGGED
            }),
            DecodeError::UnsupportedColour {
                property: ColourProperty::Matrix,
                tag: "ictcp".to_owned(),
            }
        );
        assert_eq!(
            refused(Tags {
                primaries: Tag::Named(color::Primaries::BT470M),
                ..UNTAGGED
            }),
            DecodeError::UnsupportedColour {
                property: ColourProperty::Primaries,
                tag: "bt470m".to_owned(),
            }
        );
        assert_eq!(
            refused(Tags {
                transfer: Tag::Named(color::TransferCharacteristic::Linear),
                ..UNTAGGED
            }),
            DecodeError::UnsupportedColour {
                property: ColourProperty::TransferFunction,
                tag: "linear".to_owned(),
            }
        );
        assert_eq!(
            refused(Tags {
                space: Tag::Named(color::Space::BT2020CL),
                ..UNTAGGED
            }),
            DecodeError::UnsupportedConstantLuminanceTransfer {
                tag: "not stated".to_owned(),
            }
        );
    }

    /// The tags [issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) has
    /// left. Each has no display or reconstruction model yet, see
    /// `docs/research/remaining-colour-refusals.md`. Accepting one without its own decision
    /// record and fixtures would make this test fail.
    #[test]
    fn the_tags_that_remain_refused_are_refused_by_name() {
        let refused = |tags| describe(Components::YCbCr, tags, 1080).unwrap_err();
        let unsupported = |property, tag: &str| DecodeError::UnsupportedColour {
            property,
            tag: tag.to_owned(),
        };
        for (tag, name) in [
            (color::Primaries::Reserved0, "reserved"),
            (color::Primaries::Reserved, "reserved"),
            (color::Primaries::BT470M, "bt470m"),
            (color::Primaries::Film, "film"),
            (color::Primaries::SMPTE428, "smpte428"),
            (color::Primaries::EBU3213, "ebu3213"),
        ] {
            assert_eq!(
                refused(Tags {
                    primaries: Tag::Named(tag),
                    ..UNTAGGED
                }),
                unsupported(ColourProperty::Primaries, name),
                "{name}"
            );
        }
        for (tag, name) in [
            (color::TransferCharacteristic::Reserved0, "reserved"),
            (color::TransferCharacteristic::Reserved, "reserved"),
            (color::TransferCharacteristic::Linear, "linear"),
            (color::TransferCharacteristic::Log, "log100"),
            (color::TransferCharacteristic::LogSqrt, "log316"),
            (color::TransferCharacteristic::IEC61966_2_4, "iec61966-2-4"),
            (color::TransferCharacteristic::BT1361_ECG, "bt1361e"),
            (color::TransferCharacteristic::SMPTE428, "smpte428"),
        ] {
            assert_eq!(
                refused(Tags {
                    transfer: Tag::Named(tag),
                    ..UNTAGGED
                }),
                unsupported(ColourProperty::TransferFunction, name),
                "{name}"
            );
        }
        for (tag, name) in [
            (color::Space::RGB, "gbr"),
            (color::Space::Reserved, "reserved"),
            (color::Space::SMPTE240M, "smpte240m"),
            (color::Space::SMPTE2085, "smpte2085"),
            (color::Space::ChromaDerivedNCL, "chroma-derived-nc"),
            (color::Space::ChromaDerivedCL, "chroma-derived-c"),
            (color::Space::ICTCP, "ictcp"),
            (color::Space::IPT_C2, "ipt-c2"),
            (color::Space::YCGCO_RE, "ycgco-re"),
            (color::Space::YCGCO_RO, "ycgco-ro"),
        ] {
            assert_eq!(
                refused(Tags {
                    space: Tag::Named(tag),
                    ..UNTAGGED
                }),
                unsupported(ColourProperty::Matrix, name),
                "{name}"
            );
        }
        assert_constant_luminance_transfers_refused();
    }

    /// Matrix 10 accepts only transfer codes 1, 6, 14 and 15 (ADR 0279). The decoder
    /// checks this matrix before grouping any transfer, so transfers accepted with other
    /// matrices, transfers refused on their own, and reserved ones are all named in a
    /// constant-luminance refusal here instead.
    fn assert_constant_luminance_transfers_refused() {
        let refused = |tags| describe(Components::YCbCr, tags, 1080).unwrap_err();
        for (tag, name) in [
            (color::TransferCharacteristic::GAMMA22, "bt470m"),
            (color::TransferCharacteristic::GAMMA28, "bt470bg"),
            (color::TransferCharacteristic::SMPTE240M, "smpte240m"),
            (color::TransferCharacteristic::IEC61966_2_1, "iec61966-2-1"),
            (color::TransferCharacteristic::SMPTE2084, "smpte2084"),
            (color::TransferCharacteristic::ARIB_STD_B67, "arib-std-b67"),
            (color::TransferCharacteristic::Linear, "linear"),
            (color::TransferCharacteristic::Log, "log100"),
            (color::TransferCharacteristic::LogSqrt, "log316"),
            (color::TransferCharacteristic::IEC61966_2_4, "iec61966-2-4"),
            (color::TransferCharacteristic::BT1361_ECG, "bt1361e"),
            (color::TransferCharacteristic::SMPTE428, "smpte428"),
            (color::TransferCharacteristic::Reserved0, "reserved"),
            (color::TransferCharacteristic::Reserved, "reserved"),
        ] {
            assert_eq!(
                refused(Tags {
                    transfer: Tag::Named(tag),
                    space: Tag::Named(color::Space::BT2020CL),
                    ..UNTAGGED
                }),
                DecodeError::UnsupportedConstantLuminanceTransfer {
                    tag: name.to_owned(),
                },
                "{name}"
            );
        }
        assert_eq!(
            refused(Tags {
                transfer: Tag::Number(19),
                space: Tag::Named(color::Space::BT2020CL),
                ..UNTAGGED
            }),
            DecodeError::UnsupportedConstantLuminanceTransfer {
                tag: "number 19".to_owned(),
            },
            "number 19"
        );
    }

    #[test]
    fn tags_are_written_in_words() {
        let tags = Tags {
            primaries: Tag::Named(color::Primaries::BT709),
            transfer: Tag::Number(19),
            space: Tag::Named(color::Space::Unspecified),
            range: Tag::Named(color::Range::MPEG),
        };
        assert_eq!(
            tags.to_string(),
            "primaries bt709, transfer function number 19, matrix not stated, range narrow"
        );
    }

    #[test]
    fn a_tag_number_ffmpeg_has_no_name_for_is_refused_as_that_number() {
        let refused = |tags| describe(Components::YCbCr, tags, 1080).unwrap_err();
        let number = |property, tag: &str| DecodeError::UnsupportedColour {
            property,
            tag: tag.to_owned(),
        };
        assert_eq!(
            refused(Tags {
                primaries: Tag::Number(200),
                ..UNTAGGED
            }),
            number(ColourProperty::Primaries, "number 200")
        );
        assert_eq!(
            refused(Tags {
                transfer: Tag::Number(19),
                ..UNTAGGED
            }),
            number(ColourProperty::TransferFunction, "number 19")
        );
        assert_eq!(
            refused(Tags {
                space: Tag::Number(255),
                ..UNTAGGED
            }),
            number(ColourProperty::Matrix, "number 255")
        );
        assert_eq!(
            refused(Tags {
                range: Tag::Number(3),
                ..UNTAGGED
            }),
            number(ColourProperty::Range, "number 3")
        );
    }
    #[test]
    fn unsupported_ycgco_primaries_remain_refused() {
        let tags = Tags {
            space: Tag::Named(color::Space::YCGCO),
            primaries: Tag::Named(color::Primaries::BT470M),
            transfer: Tag::Named(color::TransferCharacteristic::BT709),
            range: Tag::Named(color::Range::MPEG),
        };
        assert_eq!(
            describe(Components::YCbCr, tags, 8),
            Err(DecodeError::UnsupportedColour {
                property: ColourProperty::Primaries,
                tag: "bt470m".to_owned(),
            })
        );
    }
}
