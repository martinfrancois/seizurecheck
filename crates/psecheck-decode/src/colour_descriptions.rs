//! Follows how the sequence parameter sets of an H.264 or an HEVC stream describe the colours.
//!
//! FFmpeg takes the colour tags of a frame from its decoder context, which holds what the last
//! set FFmpeg read says. Where the set of a frame describes no colours, the frame keeps what an
//! earlier or a later set said (`h264_init_ps` in `libavcodec/h264_slice.c`, and
//! `fill_frame_props` in `libavcodec/decode.c`, which fills a frame's tags left unstated from the
//! context when FFmpeg hands the frame out). So a frame can come out with the tags of another
//! set than its own. A stream whose sets all describe the colours alike gives every frame those
//! tags. Any other stream gets no verdict. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`.

use std::fmt;

use crate::h264::Bits;

/// How one sequence parameter set describes the colours: the fields of its video usability
/// information that FFmpeg turns into tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Description {
    /// The set could not be read as far as the description.
    Unread,
    /// The set has no video signal type.
    None,
    /// The set has a video signal type: whether the samples use the full range, and the
    /// numbers of the primaries, the transfer function and the matrix when it states them.
    SignalType {
        full_range: bool,
        colours: Option<[u8; 3]>,
    },
}

impl fmt::Display for Description {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unread => write!(formatter, "a set psecheck cannot read"),
            Self::None => write!(formatter, "none"),
            Self::SignalType {
                full_range,
                colours,
            } => {
                let range = if *full_range { "full" } else { "narrow" };
                match colours {
                    Some([primaries, transfer, matrix]) => write!(
                        formatter,
                        "{range} range, primaries {primaries}, transfer function {transfer}, \
                         matrix {matrix}"
                    ),
                    None => write!(formatter, "{range} range and no colours"),
                }
            }
        }
    }
}

/// Sequence parameter sets of one stream that describe the colours in two ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mixed {
    codec: &'static str,
    first: Description,
    other: Description,
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.first == Description::Unread {
            return write!(
                formatter,
                "psecheck cannot read the colour description of a sequence parameter set of the \
                 {} stream, and FFmpeg can give a frame the colour tags of another set than its \
                 own",
                self.codec
            );
        }
        write!(
            formatter,
            "the sequence parameter sets of the {} stream describe the colours in two ways \
             ({}, then {}), and FFmpeg can give a frame the colour tags of another set than its \
             own",
            self.codec, self.first, self.other
        )
    }
}

/// The description of the first sequence parameter set of a stream, against which every later
/// set is held, and the first set that differs from it.
#[derive(Debug)]
pub(crate) struct Descriptions {
    codec: &'static str,
    first: Option<Description>,
    mixed: Option<Mixed>,
}

impl Descriptions {
    pub(crate) fn new(codec: &'static str) -> Self {
        Self {
            codec,
            first: None,
            mixed: None,
        }
    }

    /// Takes the description of a set. A set psecheck cannot read differs from every set, as
    /// what it states is not known.
    pub(crate) fn take(&mut self, description: Description) {
        let first = *self.first.get_or_insert(description);
        let differs = first != description || description == Description::Unread;
        if differs && self.mixed.is_none() {
            self.mixed = Some(Mixed {
                codec: self.codec,
                first,
                other: description,
            });
        }
    }

    /// An error once a set differed from the first, from then on.
    pub(crate) fn check(&self) -> Result<(), Mixed> {
        self.mixed.map_or(Ok(()), Err)
    }
}

/// Reads the start of the video usability information of a sequence parameter set, which H.264
/// and HEVC write alike, as far as the colour description: `ff_h2645_decode_common_vui_params`
/// in FFmpeg's `libavcodec/h2645_vui.c`. `None` when the set is cut short.
pub(crate) fn signal_type(bits: &mut Bits) -> Option<Description> {
    /// The aspect ratio that a width and a height of 16 bits each follow.
    const EXTENDED_ASPECT_RATIO: u32 = 255;
    if bits.take(1)? == 1 && bits.take(8)? == EXTENDED_ASPECT_RATIO {
        bits.skip(32)?;
    }
    if bits.take(1)? == 1 {
        let _overscan_appropriate = bits.take(1)?;
    }
    if bits.take(1)? == 0 {
        return Some(Description::None);
    }
    let _video_format = bits.take(3)?;
    let full_range = bits.take(1)? == 1;
    let colours = if bits.take(1)? == 1 {
        let mut byte = || bits.take(8).and_then(|value| u8::try_from(value).ok());
        Some([byte()?, byte()?, byte()?])
    } else {
        None
    };
    Some(Description::SignalType {
        full_range,
        colours,
    })
}
