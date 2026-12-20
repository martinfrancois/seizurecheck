//! Reads the colour chunks of each picture of a PNG stream, as a container or a list of files
//! holds one picture per packet, and the gamma a PNG or an animated PNG states.
//!
//! FFmpeg's PNG decoder copies the colours a picture's `cICP`, `sRGB`, `cHRM` or `gAMA` chunk
//! states to its decoder context as well as to the frame, and leaves the context as it is where
//! a picture states nothing (`populate_avctx_color_fields` in `libavcodec/pngdec.c`). A frame
//! without its own tags takes those of the context, so it carries the colours of another picture.
//! Why: `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.
//!
//! The same function names a transfer function for four ranges of values of a `gAMA` chunk and
//! hands on every other value without one, so the frames look as if the file stated no transfer
//! function. [`stated_gamma`] reads the chunk itself. Why:
//! `docs/adr/0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md`.

use std::fmt;

use ffmpeg_next::color;
use seizurecheck_core::colour::PngGamma;
use sha3::{Digest as _, Sha3_256};

use crate::colour::{Tag, Tags};

/// The chunks that state colours or that keep FFmpeg from reading a `gAMA` chunk.
const COLOUR_CHUNKS: [&[u8; 4]; 5] = [b"cICP", b"iCCP", b"sRGB", b"cHRM", b"gAMA"];

/// The signatures FFmpeg's decoder takes, of PNG and of MNG.
const SIGNATURES: [[u8; 8]; 2] = [
    [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
    [0x8a, b'M', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
];

/// The colour chunks of one picture: each chunk's type and data, in the order of the picture.
type Chunks = Vec<([u8; 4], Vec<u8>)>;

/// The colour chunks of the first picture of one PNG stream, against which every later picture
/// is held, and the first picture that differs from it.
#[derive(Debug)]
pub(crate) struct ColourChunks {
    first: Option<Chunks>,
    mixed: Option<Mixed>,
    /// The gamma the first picture states, see [`stated_gamma`]. The pictures of a stream that
    /// is read have the same colour chunks on the same side of their data.
    gamma: StatedGamma,
    /// Whether the first picture has a `cICP` chunk before its data, see [`has_cicp`].
    cicp: bool,
    /// The first picture's profile, if any, or the reason its colour chunks are invalid.
    pub(crate) profile: Result<Option<Profile>, String>,
}

impl Default for ColourChunks {
    fn default() -> Self {
        Self {
            first: None,
            mixed: None,
            gamma: Ok(None),
            cicp: false,
            profile: Ok(None),
        }
    }
}

/// Pictures of one PNG stream with other colour chunks than the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mixed {
    first: Chunks,
    other: Chunks,
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = |chunks: &[([u8; 4], Vec<u8>)]| {
            if chunks.is_empty() {
                return "none".to_owned();
            }
            chunks
                .iter()
                .map(|(kind, _)| String::from_utf8_lossy(kind).into_owned())
                .collect::<Vec<_>>()
                .join(" and ")
        };
        let (first, mut other) = (names(&self.first), names(&self.other));
        if first == other {
            other = format!("{other} with other values");
        }
        write!(
            formatter,
            "the pictures of the PNG stream state the colours in two ways (colour chunks \
             {first}, then {other}), and FFmpeg can give a frame the colour tags of another \
             picture than its own"
        )
    }
}

impl ColourChunks {
    /// Reads a packet, which holds one picture. An error once a picture, this one or one
    /// before, has other colour chunks than the first. A picture whose chunks cannot be followed
    /// changes nothing: FFmpeg reports it at error level, which ends the decoding as damage.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Mixed> {
        let Some(chunks) = colour_chunks(data) else {
            return self.check();
        };
        if self.first.is_none()
            && let Some(rest) = after_the_signature(data)
        {
            let header = self::chunks(rest);
            self.profile = Profile::of(header.clone());
            self.cicp = has_cicp(header.clone());
            self.gamma = stated_gamma(header);
        }
        let first = self.first.get_or_insert_with(|| chunks.clone());
        if *first != chunks && self.mixed.is_none() {
            self.mixed = Some(Mixed {
                first: first.clone(),
                other: chunks,
            });
        }
        self.check()
    }

    /// An error once a picture differed from the first, from then on.
    fn check(&self) -> Result<(), Mixed> {
        self.mixed.clone().map_or(Ok(()), Err)
    }

    /// The gamma that the first picture read so far states before its data, or why its `gAMA`
    /// chunks are not read.
    pub(crate) fn gamma(&self) -> StatedGamma {
        self.gamma
    }

    /// Whether the first picture read so far has a `cICP` chunk before its data.
    pub(crate) fn cicp(&self) -> bool {
        self.cicp
    }

    /// Whether a picture has been read.
    pub(crate) fn saw_picture(&self) -> bool {
        self.first.is_some()
    }
}

/// The colour chunks of a picture, with `IDAT` before the first that follows picture data:
/// FFmpeg sets the tags of a frame at its first `IDAT` chunk and libpng passes over a colour
/// chunk after it, so two pictures state the colours alike only where their chunks stand on the
/// same side of the data. `None` when the picture has no
/// signature FFmpeg takes, or a chunk runs past the end before `IEND`: FFmpeg logs
/// "Invalid PNG signature", "chunk too big" or how many bytes are left at error level
/// (`decode_frame_png` and `decode_frame_common` in `libavcodec/pngdec.c`).
fn colour_chunks(data: &[u8]) -> Option<Chunks> {
    let mut found = Vec::new();
    let mut after_data = false;
    for (kind, body) in chunks(after_the_signature(data)?) {
        match &kind {
            b"IEND" => return Some(found),
            b"IDAT" => after_data = true,
            kind if COLOUR_CHUNKS.contains(&kind) => {
                if after_data && found.iter().all(|(kind, _)| kind != b"IDAT") {
                    found.push((*b"IDAT", Vec::new()));
                }
                found.push((*kind, body.to_vec()));
            }
            _ => {}
        }
    }
    None
}

/// Whether `data` starts with a PNG or MNG signature FFmpeg takes.
pub(crate) fn starts_with_signature(data: &[u8]) -> bool {
    data.first_chunk::<8>()
        .is_some_and(|signature| SIGNATURES.contains(signature))
}

/// The chunks of a picture, after a signature FFmpeg takes.
fn after_the_signature(data: &[u8]) -> Option<&[u8]> {
    let (signature, rest) = data.split_first_chunk::<8>()?;
    SIGNATURES.contains(signature).then_some(rest)
}

/// The type and the data of each chunk in `rest`, which starts at a chunk, up to the first
/// chunk whose data runs past the end. A chunk whose check value is cut is the last.
fn chunks(mut rest: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> + Clone {
    std::iter::from_fn(move || {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let (kind, after) = after.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
        let (body, after) = after.split_at_checked(length)?;
        // The check value after the data.
        rest = after.get(4..).unwrap_or_default();
        Some((*kind, body))
    })
}

/// The name in a PNG's `iCCP` chunk labels the profile in diagnostics. It says nothing
/// about the primaries or curve. FFmpeg puts the decompressed bytes on the frame
/// unless a `cICP` chunk supplies the tags.
#[derive(Debug)]
pub(crate) enum Profile {
    Single { name: String, rgb: bool },
    WithCicp(String),
}

impl Profile {
    /// Check the chunks that override gamma even when there is no profile.
    fn of<'a>(chunks: impl Iterator<Item = ([u8; 4], &'a [u8])>) -> Result<Option<Self>, String> {
        let (mut profile, mut cicp, mut intent) = (None, None, None);
        let mut rgb = false;
        for (kind, data) in chunks {
            let (slot, name) = match &kind {
                b"IDAT" | b"IEND" => break,
                b"IHDR" => {
                    rgb = matches!(data.get(9), Some(2 | 3 | 6));
                    continue;
                }
                b"iCCP" => (&mut profile, "iCCP"),
                b"cICP" => (&mut cicp, "cICP"),
                b"sRGB" => (&mut intent, "sRGB"),
                _ => continue,
            };
            if slot.replace(data).is_some() {
                return Err(format!(
                    "the PNG has more than one {name} chunk before its picture data"
                ));
            }
        }
        if let Some(data) = cicp {
            check_cicp(data)?;
        }
        if let Some(data) = intent {
            check_srgb(data)?;
        }
        let Some(data) = profile else {
            return Ok(None);
        };
        // PNG 3, 11.3.2.3 gives the name up to 79 Latin-1 bytes. It need not be UTF-8.
        let name = data
            .iter()
            .copied()
            .take(79)
            .take_while(|&b| b != 0)
            .map(char::from)
            .collect();
        Ok(Some(if cicp.is_some() {
            Self::WithCicp(name)
        } else {
            Self::Single { name, rgb }
        }))
    }

    /// The two profiles use the sRGB curve. Any other curve needs its own evidence.
    /// See `docs/adr/0424-png-icc-profiles-are-recognised-by-their-contents.md`.
    pub(crate) fn tags(&self, tags: Tags, bytes: Option<&[u8]>) -> Result<Tags, String> {
        let (name, rgb) = match self {
            Self::WithCicp(name) => {
                if tags.primaries == Tag::Named(color::Primaries::Unspecified)
                    || tags.transfer == Tag::Named(color::TransferCharacteristic::Unspecified)
                    || tags.range == Tag::Named(color::Range::Unspecified)
                {
                    return Err(format!(
                        "the cICP chunk leaves the colour description incomplete and FFmpeg \
                         withholds the ICC profile named {name:?}. Export the image with a \
                         complete cICP chunk or with the profile alone"
                    ));
                }
                return Ok(tags);
            }
            Self::Single { name, rgb } => (name, *rgb),
        };
        let Some(primaries) = bytes.filter(|_| rgb).and_then(profile_primaries) else {
            return Err(format!(
                "the PNG has an unsupported ICC profile named {name:?}. Convert the image to \
                 sRGB and export it with an sRGB chunk"
            ));
        };
        Ok(Tags {
            primaries: Tag::Named(primaries),
            transfer: Tag::Named(color::TransferCharacteristic::IEC61966_2_1),
            space: Tag::Named(color::Space::RGB),
            range: Tag::Named(color::Range::JPEG),
        })
    }
}

/// FFmpeg reads a missing byte as zero and reports RGB even for a nonzero matrix.
fn check_cicp(data: &[u8]) -> Result<(), String> {
    match data {
        [_, _, 0, 0 | 1] => Ok(()),
        [_, _, 0, range] => Err(format!(
            "the cICP chunk of the PNG states range {range}, where PNG allows only 0 or 1"
        )),
        [_, _, matrix, _] => Err(format!(
            "the cICP chunk of the PNG states matrix {matrix}, where PNG requires the identity matrix (0)"
        )),
        _ => Err(format!(
            "the cICP chunk of the PNG holds {} {}, where a colour description takes 4",
            data.len(),
            if data.len() == 1 { "byte" } else { "bytes" }
        )),
    }
}

/// FFmpeg sets its sRGB flag even when the rendering intent is absent.
fn check_srgb(data: &[u8]) -> Result<(), String> {
    match data {
        [0..=3] => Ok(()),
        [intent] => Err(format!(
            "the sRGB chunk of the PNG states rendering intent {intent}, where PNG allows 0 to 3"
        )),
        _ => Err(format!(
            "the sRGB chunk of the PNG holds {} bytes, where a rendering intent takes 1",
            data.len()
        )),
    }
}

/// SHA3-256 over the entire decompressed Compact ICC Profiles v4 file. Both files
/// have 480 bytes. Skip hashing anything larger.
fn profile_primaries(bytes: &[u8]) -> Option<color::Primaries> {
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
    if bytes.len() != 480 {
        return None;
    }
    let digest: [u8; 32] = Sha3_256::digest(bytes).into();
    match digest {
        SRGB => Some(color::Primaries::BT709),
        DISPLAY_P3 => Some(color::Primaries::SMPTE432),
        _ => None,
    }
}

/// Why the `gAMA` chunks before the data of a picture are not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnreadGamma {
    /// More than one chunk. The PNG specification (Third Edition, 5.6) allows one, and FFmpeg
    /// reads the last where libpng and the `png` crate that Chromium uses read the first.
    Several,
    /// A chunk of this many bytes, where a gamma takes four. FFmpeg reads the first four and
    /// takes fewer as 0, and libpng passes over the chunk.
    Length(usize),
}

impl fmt::Display for UnreadGamma {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Several => {
                formatter.write_str("the PNG has more than one gAMA chunk before its picture data")
            }
            Self::Length(length) => write!(
                formatter,
                "the gAMA chunk of the PNG holds {length} bytes, where a gamma takes 4"
            ),
        }
    }
}

/// The gamma a PNG states, `None` where it states none, or why its `gAMA` chunks are not read.
pub(crate) type StatedGamma = Result<Option<PngGamma>, UnreadGamma>;

/// The gamma that the chunks before the data of a picture state. `chunks` starts after the
/// signature of a PNG picture, or at the first chunk of an animated PNG as FFmpeg's reader hands
/// it on.
///
/// A `gAMA` chunk of 0 states nothing: the PNG specification (Third Edition, 13.13) calls it
/// meaningless, and FFmpeg, libpng and Chromium pass over it. An `iCCP` chunk before the data
/// puts its profile in the place of the gamma. An `sRGB` or a `cICP` chunk does too, and those
/// give the frames a transfer tag, which the caller sees. A chunk after the first `IDAT` comes
/// too late: FFmpeg has set the colour tags of the frame by then, and libpng and the `png` crate
/// pass over it.
pub(crate) fn stated_gamma<'a>(
    chunks: impl Iterator<Item = ([u8; 4], &'a [u8])> + Clone,
) -> StatedGamma {
    let mut before_the_data = chunks.take_while(|(kind, _)| !matches!(kind, b"IDAT" | b"IEND"));
    let mut gammas = before_the_data
        .clone()
        .filter(|(kind, _)| kind == b"gAMA")
        .map(|(_, body)| body);
    let Some(body) = gammas.next() else {
        return Ok(None);
    };
    if gammas.next().is_some() {
        return Err(UnreadGamma::Several);
    }
    let scaled = <[u8; 4]>::try_from(body)
        .map(u32::from_be_bytes)
        .map_err(|_| UnreadGamma::Length(body.len()))?;
    let profile = before_the_data.any(|(kind, _)| &kind == b"iCCP");
    Ok(PngGamma::new(scaled).filter(|_| !profile))
}

/// Whether a `cICP` chunk stands before the data of a picture. FFmpeg takes the transfer tag of
/// the frames from such a chunk and never from the `gAMA` chunk beside it
/// (`populate_avctx_color_fields` in `libavcodec/pngdec.c`), so a tag the frames carry comes
/// from the `cICP` chunk. `chunks` starts as for [`stated_gamma`].
pub(crate) fn has_cicp<'a>(chunks: impl Iterator<Item = ([u8; 4], &'a [u8])>) -> bool {
    chunks
        .take_while(|(kind, _)| !matches!(kind, b"IDAT" | b"IEND"))
        .any(|(kind, _)| &kind == b"cICP")
}

/// A separate default image puts `IDAT` in the configuration. FFmpeg continues
/// reading colour chunks up to the first `fdAT`, on either side of the first `fcTL`.
fn animation_profile(configuration: &[u8], packet: &[u8]) -> Result<Option<Profile>, String> {
    let mut rest = chunks(configuration);
    if rest.any(|(kind, _)| &kind == b"IDAT") {
        for (kind, _) in rest.chain(chunks(packet)) {
            let name = match &kind {
                b"fdAT" | b"IEND" => break,
                b"iCCP" => "an iCCP",
                b"cICP" => "a cICP",
                b"sRGB" => "an sRGB",
                _ => continue,
            };
            return Err(format!(
                "the animated PNG has {name} chunk after the default image and before the first animation frame"
            ));
        }
    }
    // Only the animation decoder reads fdAT as picture data. In an independent
    // PNG picture FFmpeg still reads colour chunks up to IDAT.
    Profile::of(
        chunks(configuration)
            .chain(chunks(packet))
            .take_while(|(kind, _)| kind != b"fdAT"),
    )
}

/// The gamma an animated PNG states before the data of its first frame. FFmpeg's reader of
/// animated PNG hands on the chunks before the first `fcTL` chunk as the configuration of the
/// stream, and the chunks from there to the picture data at the start of the first packet
/// (`apng_read_header` and `apng_read_packet` in `libavformat/apngdec.c`). A `gAMA` chunk counts
/// in either place, for FFmpeg's decoder as for libpng. No frame comes before the first packet.
#[derive(Debug)]
pub(crate) struct AnimationHeader {
    /// The chunks of the configuration, until the first packet has come.
    configuration: Option<Vec<u8>>,
    stated: StatedGamma,
    /// Whether a `cICP` chunk stands before the data of the first frame, see [`has_cicp`].
    cicp: bool,
    /// The animation's profile, if any, or the reason its colour chunks are invalid.
    pub(crate) profile: Result<Option<Profile>, String>,
}

impl AnimationHeader {
    /// `configuration` is the chunks before the first frame.
    pub(crate) fn new(configuration: &[u8]) -> Self {
        Self {
            configuration: Some(configuration.to_vec()),
            stated: Ok(None),
            cicp: false,
            profile: Ok(None),
        }
    }

    /// Reads a packet, which holds one frame, and gives the gamma stated up to it.
    pub(crate) fn packet(&mut self, data: &[u8]) -> StatedGamma {
        if let Some(configuration) = self.configuration.take() {
            self.profile = animation_profile(&configuration, data);
            self.stated = stated_gamma(chunks(&configuration).chain(chunks(data)));
            self.cicp = has_cicp(chunks(&configuration).chain(chunks(data)));
        }
        self.stated
    }

    /// Whether a `cICP` chunk stands before the data of the first frame, once its packet has
    /// come.
    pub(crate) fn cicp(&self) -> bool {
        self.cicp
    }

    /// The gamma that the chunks before the data of the first frame state, once its packet has
    /// come.
    pub(crate) fn gamma(&self) -> StatedGamma {
        self.stated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chunk with a check value of zeros, which seizurecheck does not look at.
    fn chunk(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let length = u32::try_from(body.len()).unwrap().to_be_bytes();
        [&length[..], &kind, body, &[0; 4]].concat()
    }

    /// A picture with the chunks given between its header and its data.
    fn picture(colour_chunks: &[Vec<u8>]) -> Vec<u8> {
        [
            SIGNATURES[0].to_vec(),
            chunk(*b"IHDR", &[0; 13]),
            colour_chunks.concat(),
            chunk(*b"IDAT", &[1, 2, 3]),
            chunk(*b"IEND", &[]),
        ]
        .concat()
    }

    fn message(check: Result<(), Mixed>) -> String {
        check
            .err()
            .map(|mixed| mixed.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn an_fdat_chunk_in_an_independent_picture_does_not_hide_the_profile() {
        let mut chunks = ColourChunks::default();
        let data = picture(&[chunk(*b"fdAT", &[0; 5]), chunk(*b"iCCP", b"P3\0\0")]);
        assert_eq!(chunks.packet(&data), Ok(()));
        assert!(matches!(
            chunks.profile,
            Ok(Some(Profile::Single { name, .. })) if name == "P3"
        ));
    }

    #[test]
    fn pictures_with_the_same_colour_chunks_are_read() {
        let gamma = chunk(*b"gAMA", &45_455_u32.to_be_bytes());
        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture(std::slice::from_ref(&gamma))),
            Ok(())
        );
        assert_eq!(chunks.packet(&picture(&[gamma])), Ok(()));
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&picture(&[])), Ok(()));
        assert_eq!(chunks.packet(&picture(&[chunk(*b"pHYs", &[0; 9])])), Ok(()));
    }

    #[test]
    fn pictures_with_other_colour_chunks_are_refused() {
        let gamma = chunk(*b"gAMA", &45_455_u32.to_be_bytes());
        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture(std::slice::from_ref(&gamma))),
            Ok(())
        );
        assert_eq!(
            message(chunks.packet(&picture(&[]))),
            "the pictures of the PNG stream state the colours in two ways (colour chunks gAMA, \
             then none), and FFmpeg can give a frame the colour tags of another picture than \
             its own"
        );
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&picture(&[gamma])), Ok(()));
        let other_gamma = chunk(*b"gAMA", &100_000_u32.to_be_bytes());
        let srgb = chunk(*b"sRGB", &[0]);
        assert_eq!(
            message(chunks.packet(&picture(&[srgb, other_gamma]))),
            "the pictures of the PNG stream state the colours in two ways (colour chunks gAMA, \
             then sRGB and gAMA), and FFmpeg can give a frame the colour tags of another \
             picture than its own"
        );
    }

    #[test]
    fn the_same_chunks_with_other_values_are_refused() {
        let mut chunks = ColourChunks::default();
        let cicp = |range| chunk(*b"cICP", &[1, 1, 0, range]);
        assert_eq!(chunks.packet(&picture(&[cicp(1)])), Ok(()));
        assert!(
            message(chunks.packet(&picture(&[cicp(0)])))
                .contains("(colour chunks cICP, then cICP with other values)")
        );
    }

    #[test]
    fn a_picture_ffmpeg_reports_as_damaged_changes_nothing() {
        let gamma = chunk(*b"gAMA", &45_455_u32.to_be_bytes());
        let whole = picture(std::slice::from_ref(&gamma));
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&whole), Ok(()));
        assert_eq!(chunks.packet(&whole[..whole.len() - 6]), Ok(()));
        assert_eq!(chunks.packet(b"not a picture"), Ok(()));
        assert_eq!(colour_chunks(&whole[..whole.len() - 6]), None);
        assert_eq!(chunks.packet(&whole), Ok(()));
    }

    /// The chunks of a picture before its data, after its signature.
    fn header(chunks: &[Vec<u8>]) -> Vec<u8> {
        [chunk(*b"IHDR", &[0; 13]), chunks.concat()].concat()
    }

    fn gamma(scaled: u32) -> Vec<u8> {
        chunk(*b"gAMA", &scaled.to_be_bytes())
    }

    /// The gamma that chunks state, the first of which starts `bytes`.
    fn stated(bytes: &[u8]) -> StatedGamma {
        stated_gamma(chunks(bytes))
    }

    #[test]
    fn a_gama_chunk_before_the_data_states_its_gamma() {
        assert_eq!(stated(&header(&[])), Ok(None));
        assert_eq!(stated(&header(&[gamma(55_556)])), Ok(PngGamma::new(55_556)));
        let with_others = [
            chunk(*b"cHRM", &[0; 32]),
            gamma(45_455),
            chunk(*b"PLTE", &[0; 3]),
        ];
        assert_eq!(stated(&header(&with_others)), Ok(PngGamma::new(45_455)));
        let after_the_palette = [chunk(*b"PLTE", &[0; 3]), gamma(55_556)];
        assert_eq!(
            stated(&header(&after_the_palette)),
            Ok(PngGamma::new(55_556))
        );
        let before_the_data = [header(&[gamma(55_556)]), chunk(*b"IDAT", &[1])].concat();
        assert_eq!(stated(&before_the_data), Ok(PngGamma::new(55_556)));
    }

    #[test]
    fn a_gama_chunk_of_zero_states_nothing() {
        assert_eq!(stated(&header(&[gamma(0)])), Ok(None));
    }

    #[test]
    fn a_gama_chunk_that_is_not_four_bytes_long_is_an_error() {
        for (body, length) in [
            (&[][..], 0),
            (&[0, 0xd9, 0x04][..], 3),
            // 55,556 and one more byte.
            (&[0, 0, 0xd9, 0x04, 7][..], 5),
        ] {
            let other_length = chunk(*b"gAMA", body);
            assert_eq!(
                stated(&header(std::slice::from_ref(&other_length))),
                Err(UnreadGamma::Length(length))
            );
            // Also beside a profile or an `sRGB` chunk, and not after the data.
            for kind in [*b"iCCP", *b"sRGB"] {
                assert_eq!(
                    stated(&header(&[chunk(kind, &[0]), other_length.clone()])),
                    Err(UnreadGamma::Length(length)),
                    "{kind:?}"
                );
            }
            let late = [header(&[]), chunk(*b"IDAT", &[1]), other_length].concat();
            assert_eq!(stated(&late), Ok(None));
        }
        assert_eq!(
            UnreadGamma::Length(5).to_string(),
            "the gAMA chunk of the PNG holds 5 bytes, where a gamma takes 4"
        );
    }

    #[test]
    fn a_gama_chunk_after_the_data_or_the_end_states_nothing() {
        for end in [*b"IDAT", *b"IEND"] {
            let late = [header(&[]), chunk(end, &[1]), gamma(55_556)].concat();
            assert_eq!(stated(&late), Ok(None), "{end:?}");
        }
        // A chunk whose data runs past the end is where FFmpeg stops too: the 16 bytes of the
        // `gAMA` chunk are fewer than the 17 the `tEXt` chunk says it holds.
        let cut = [header(&[]), 17_u32.to_be_bytes().to_vec(), b"tEXt".to_vec()].concat();
        assert_eq!(stated(&[cut, gamma(55_556)].concat()), Ok(None));
        let whole = [header(&[]), chunk(*b"tEXt", &[0; 17]), gamma(55_556)].concat();
        assert_eq!(stated(&whole), Ok(PngGamma::new(55_556)));
    }

    #[test]
    fn a_profile_takes_the_place_of_the_gamma_and_other_colour_chunks_do_not() {
        let profile = chunk(*b"iCCP", b"x\0\0");
        assert_eq!(stated(&header(&[profile.clone(), gamma(55_556)])), Ok(None));
        assert_eq!(stated(&header(&[gamma(55_556), profile.clone()])), Ok(None));
        let late = [header(&[gamma(55_556)]), chunk(*b"IDAT", &[1]), profile].concat();
        assert_eq!(stated(&late), Ok(PngGamma::new(55_556)));
        for kind in [*b"sRGB", *b"cICP", *b"cHRM"] {
            assert_eq!(
                stated(&header(&[chunk(kind, &[0; 4]), gamma(55_556)])),
                Ok(PngGamma::new(55_556)),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn two_gama_chunks_before_the_data_are_an_error() {
        for (first, second) in [
            (55_556, 45_455),
            (45_455, 45_455),
            (55_556, 0),
            (0, 55_556),
            (0, 0),
        ] {
            assert_eq!(
                stated(&header(&[gamma(first), gamma(second)])),
                Err(UnreadGamma::Several),
                "{first} and {second}"
            );
        }
        let with_a_profile = [gamma(55_556), chunk(*b"iCCP", b"x\0\0"), gamma(55_556)];
        assert_eq!(stated(&header(&with_a_profile)), Err(UnreadGamma::Several));
        let one_too_late = [
            header(&[gamma(55_556)]),
            chunk(*b"IDAT", &[1]),
            gamma(45_455),
        ]
        .concat();
        assert_eq!(stated(&one_too_late), Ok(PngGamma::new(55_556)));
        assert_eq!(
            UnreadGamma::Several.to_string(),
            "the PNG has more than one gAMA chunk before its picture data"
        );
    }

    /// A picture with a `gAMA` chunk of 45,455 before its data and one after it.
    fn picture_with_a_gamma_on_each_side_of_its_data() -> Vec<u8> {
        [
            SIGNATURES[0].to_vec(),
            header(&[gamma(45_455)]),
            chunk(*b"IDAT", &[1]),
            gamma(45_455),
            chunk(*b"IEND", &[]),
        ]
        .concat()
    }

    #[test]
    fn a_stream_of_pictures_states_the_gamma_of_its_first_picture() {
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.gamma(), Ok(None));
        // FFmpeg reports a picture without an end as damaged.
        assert_eq!(chunks.packet(b"not a picture"), Ok(()));
        assert_eq!(chunks.gamma(), Ok(None));
        assert_eq!(chunks.packet(&picture(&[gamma(55_556)])), Ok(()));
        assert_eq!(chunks.gamma(), Ok(PngGamma::new(55_556)));
        assert_eq!(chunks.packet(&picture(&[gamma(55_556)])), Ok(()));
        assert_eq!(chunks.gamma(), Ok(PngGamma::new(55_556)));

        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture_with_a_gamma_on_each_side_of_its_data()),
            Ok(())
        );
        assert_eq!(chunks.gamma(), Ok(PngGamma::new(45_455)));

        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture(&[gamma(55_556), gamma(55_556)])),
            Ok(())
        );
        assert_eq!(chunks.gamma(), Err(UnreadGamma::Several));
    }

    /// FFmpeg gives the second picture the `sRGB` tag of the first, and libpng passes over an
    /// `sRGB` chunk after the data and follows the `gAMA` chunk. The next two pictures have two
    /// `gAMA` chunks, one of them before the data and then both. The last two have a `cHRM` and
    /// a `gAMA` chunk after their data, with one or two `IDAT` chunks in front.
    #[test]
    fn the_same_colour_chunks_on_the_other_side_of_the_data_are_refused() {
        let srgb = chunk(*b"sRGB", &[0]);
        let late = [
            SIGNATURES[0].to_vec(),
            header(&[gamma(55_556)]),
            chunk(*b"IDAT", &[1]),
            srgb.clone(),
            chunk(*b"IEND", &[]),
        ]
        .concat();
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&picture(&[gamma(55_556), srgb])), Ok(()));
        assert_eq!(
            message(chunks.packet(&late)),
            "the pictures of the PNG stream state the colours in two ways (colour chunks gAMA \
             and sRGB, then gAMA and IDAT and sRGB), and FFmpeg can give a frame the colour \
             tags of another picture than its own"
        );
        let mut chunks = ColourChunks::default();
        assert_eq!(chunks.packet(&late), Ok(()));
        assert_eq!(chunks.packet(&late), Ok(()));

        let mut chunks = ColourChunks::default();
        assert_eq!(
            chunks.packet(&picture_with_a_gamma_on_each_side_of_its_data()),
            Ok(())
        );
        assert!(
            message(chunks.packet(&picture(&[gamma(45_455), gamma(45_455)])))
                .contains("(colour chunks gAMA and IDAT and gAMA, then gAMA and gAMA)")
        );

        // Only the first chunk of picture data counts as the place.
        let after = |chunks: &[Vec<u8>]| {
            let end = chunk(*b"IEND", &[]);
            [SIGNATURES[0].to_vec(), header(&[]), chunks.concat(), end].concat()
        };
        let (data, chromaticities) = (chunk(*b"IDAT", &[1]), chunk(*b"cHRM", &[0; 32]));
        let mut chunks = ColourChunks::default();
        let together = [data.clone(), data.clone(), chromaticities.clone(), gamma(1)];
        assert_eq!(chunks.packet(&after(&together)), Ok(()));
        let apart = [data.clone(), chromaticities, data, gamma(1)];
        assert_eq!(chunks.packet(&after(&apart)), Ok(()));
    }

    /// The first packet of an animated PNG: its `fcTL` chunk, `chunks`, and the picture data.
    fn first_packet(chunks: &[Vec<u8>]) -> Vec<u8> {
        [
            chunk(*b"fcTL", &[0; 26]),
            chunks.concat(),
            chunk(*b"IDAT", &[1]),
        ]
        .concat()
    }

    #[test]
    fn no_colour_chunk_can_replace_the_description_after_a_separate_default_image() {
        let configuration = [header(&[]), chunk(*b"IDAT", &[1])].concat();
        let control = chunk(*b"fcTL", &[0; 26]);
        let frame = chunk(*b"fdAT", &[0; 5]);
        for (kind, name) in [
            (*b"iCCP", "an iCCP"),
            (*b"cICP", "a cICP"),
            (*b"sRGB", "an sRGB"),
        ] {
            let late = chunk(kind, &[0]);
            for (header, packet) in [
                (
                    [&configuration[..], &late].concat(),
                    [&control[..], &frame].concat(),
                ),
                (
                    configuration.clone(),
                    [&control[..], &late, &frame].concat(),
                ),
            ] {
                let mut animation = AnimationHeader::new(&header);
                assert_eq!(animation.packet(&packet), Ok(None));
                assert_eq!(
                    animation.profile.unwrap_err(),
                    format!(
                        "the animated PNG has {name} chunk after the default image and before the first animation frame"
                    )
                );
            }
        }
    }

    #[test]
    fn an_animated_png_states_its_gamma_before_or_after_the_first_fctl_chunk() {
        let mut before = AnimationHeader::new(&header(&[gamma(55_556)]));
        assert_eq!(before.packet(&first_packet(&[])), Ok(PngGamma::new(55_556)));
        assert_eq!(before.gamma(), Ok(PngGamma::new(55_556)));

        let mut after = AnimationHeader::new(&header(&[]));
        assert_eq!(
            after.packet(&first_packet(&[gamma(55_556)])),
            Ok(PngGamma::new(55_556))
        );
        assert_eq!(after.gamma(), Ok(PngGamma::new(55_556)));

        let mut both = AnimationHeader::new(&header(&[gamma(45_455)]));
        assert_eq!(
            both.packet(&first_packet(&[gamma(55_556)])),
            Err(UnreadGamma::Several)
        );
        assert_eq!(both.gamma(), Err(UnreadGamma::Several));

        let mut profile = AnimationHeader::new(&header(&[chunk(*b"iCCP", b"x\0\0")]));
        assert_eq!(profile.packet(&first_packet(&[gamma(55_556)])), Ok(None));
        assert_eq!(profile.gamma(), Ok(None));
    }

    #[test]
    fn a_gama_chunk_of_a_later_frame_of_an_animated_png_states_nothing() {
        let mut animation = AnimationHeader::new(&header(&[]));
        assert_eq!(animation.packet(&first_packet(&[])), Ok(None));
        assert_eq!(animation.packet(&first_packet(&[gamma(55_556)])), Ok(None));
        assert_eq!(animation.gamma(), Ok(None));

        let mut data_in_the_configuration =
            AnimationHeader::new(&[header(&[]), chunk(*b"IDAT", &[1])].concat());
        assert_eq!(
            data_in_the_configuration.packet(&first_packet(&[gamma(55_556)])),
            Ok(None)
        );
    }
}
