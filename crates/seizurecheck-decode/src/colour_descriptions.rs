//! Follows how the headers of a stream that state its colours describe them: the sequence
//! parameter sets of H.264 and HEVC, the sequence headers of AV1 and the visual object headers of
//! MPEG-4 Part 2.
//!
//! FFmpeg takes the colour tags of a frame from its decoder context, which holds what the last
//! header FFmpeg read says. Where the header of a frame describes no colours, the frame keeps
//! what an earlier or a later header said (`h264_init_ps` in `libavcodec/h264_slice.c`, and
//! `fill_frame_props` in `libavcodec/decode.c`, which fills a frame's tags left unstated from the
//! context when FFmpeg hands the frame out). So a frame can come out with the tags of another
//! header than its own. A stream whose headers all describe the colours alike gives every frame
//! those tags. Any other stream gets no verdict. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`
//! and `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use std::fmt;

use crate::h264::Bits;

/// How one header describes the colours: the fields FFmpeg turns into tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Description {
    /// The header could not be read as far as the description.
    Unread,
    /// The header has no video signal type, or the frame has no header before it.
    None,
    /// The header has a video signal type: whether the samples use the full range, and the
    /// numbers of the primaries, the transfer function and the matrix when it states them.
    SignalType {
        full_range: bool,
        colours: Option<[u8; 3]>,
    },
}

impl fmt::Display for Description {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unread => write!(formatter, "one seizurecheck cannot read"),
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

/// What a codec calls the headers that state its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Headers {
    /// One header: "sequence parameter set".
    pub(crate) one: &'static str,
    /// Several of them: "sequence parameter sets".
    pub(crate) many: &'static str,
    /// One of them after "another": "set".
    pub(crate) short: &'static str,
}

/// The sequence parameter sets of H.264 and HEVC.
pub(crate) const SEQUENCE_PARAMETER_SETS: Headers = Headers {
    one: "sequence parameter set",
    many: "sequence parameter sets",
    short: "set",
};

/// Headers of one stream that describe the colours in two ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mixed {
    codec: &'static str,
    headers: Headers,
    first: Description,
    other: Description,
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Headers { one, many, short } = self.headers;
        let codec = self.codec;
        if self.first == Description::Unread {
            return write!(
                formatter,
                "seizurecheck cannot read the colour description of a {one} of the {codec} stream, \
                 and FFmpeg can give a frame the colour tags of another {short} than its own"
            );
        }
        write!(
            formatter,
            "the {many} of the {codec} stream describe the colours in two ways ({}, then {}), \
             and FFmpeg can give a frame the colour tags of another {short} than its own",
            self.first, self.other
        )
    }
}

/// The description of the first header of a stream, against which every later header is held,
/// and the first header that differs from it.
#[derive(Debug)]
pub(crate) struct Descriptions {
    codec: &'static str,
    headers: Headers,
    first: Option<Description>,
    mixed: Option<Mixed>,
}

impl Descriptions {
    pub(crate) fn new(codec: &'static str, headers: Headers) -> Self {
        Self {
            codec,
            headers,
            first: None,
            mixed: None,
        }
    }

    /// Whether no header was taken yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.first.is_none()
    }

    /// Takes the description of a header. A header seizurecheck cannot read differs from every
    /// header, as what it states is not known.
    pub(crate) fn take(&mut self, description: Description) {
        let first = *self.first.get_or_insert(description);
        let differs = first != description || description == Description::Unread;
        if differs && self.mixed.is_none() {
            self.mixed = Some(Mixed {
                codec: self.codec,
                headers: self.headers,
                first,
                other: description,
            });
        }
    }

    /// The number of the transfer function the first header states, if it states one.
    pub(crate) fn first_transfer(&self) -> Option<u8> {
        match self.first {
            Some(Description::SignalType {
                colours: Some([_, transfer, _]),
                ..
            }) => Some(transfer),
            _ => None,
        }
    }

    /// An error once a header differed from the first, from then on.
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
    video_signal_type(bits)
}

/// Reads `video_signal_type_present_flag` and the fields after it, which H.264, HEVC and MPEG-4
/// Part 2 write alike. `None` when they are cut short.
pub(crate) fn video_signal_type(bits: &mut Bits) -> Option<Description> {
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

/// Packs bits written as ones and zeros, spaces left out, with the stop bit after them.
#[cfg(test)]
pub(crate) fn from_bits(bits: &str) -> Vec<u8> {
    let mut bits: Vec<u8> = bits
        .bytes()
        .filter(|&bit| bit != b' ')
        .map(|bit| bit - b'0')
        .collect();
    bits.push(1);
    bits.chunks(8)
        .map(|chunk| {
            chunk
                .iter()
                .enumerate()
                .fold(0, |byte, (index, &bit)| byte | (bit << (7 - index)))
        })
        .collect()
}
