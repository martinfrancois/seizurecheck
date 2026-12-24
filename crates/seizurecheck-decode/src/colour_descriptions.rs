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
//! those tags, and so does one whose headers state every number in which they differ: FFmpeg gives a
//! frame its tags before it reads a later header, and fills in only what is unstated. The numbers
//! do not help where decoders differ in the header a frame has: a set that FFmpeg made up, an H.264
//! slice whose picture parameter set was read with an earlier sequence parameter set of the same number,
//! and a visual object header of MPEG-4 Part 2 after a picture of the same packet, which FFmpeg passes
//! over. Such a stream, and any other, gets no verdict. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`,
//! `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`
//! and `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.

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

impl Description {
    /// Whether a frame keeps the tags of its own header among headers of both descriptions: they are
    /// the same, or both state each number in which they differ, in the same range.
    fn goes_with(self, other: Self) -> bool {
        match (self, other) {
            (Self::Unread, _) | (_, Self::Unread) => false,
            (
                Self::SignalType {
                    full_range,
                    colours: Some(colours),
                },
                Self::SignalType {
                    full_range: other_full_range,
                    colours: Some(others),
                },
            ) => {
                full_range == other_full_range
                    && colours.into_iter().zip(others).zip(NUMBERS).all(
                        |((one, other), numbers)| {
                            one == other || (numbers.state(one) && numbers.state(other))
                        },
                    )
            }
            _ => self == other,
        }
    }
}

/// The numbers of one property that state something. FFmpeg reads a reserved number and one without a name
/// as unstated (`ff_h2645_decode_common_vui_params` in `libavcodec/h2645_vui.c`).
#[derive(Clone, Copy, Debug)]
struct Numbers {
    /// The highest number that every version of FFmpeg in use has a name for.
    last: u8,
    /// The number 2, for colours that are unknown or given in another way, and the reserved numbers
    /// (ITU-T H.273, 8.1 to 8.3).
    unstated: &'static [u8],
}

impl Numbers {
    fn state(self, number: u8) -> bool {
        number <= self.last && !self.unstated.contains(&number)
    }
}

/// Those of the primaries, the transfer function and the matrix, whose number 0 is R'G'B'.
const NUMBERS: [Numbers; 3] = [
    Numbers {
        last: 12,
        unstated: &[0, 2, 3],
    },
    Numbers {
        last: 18,
        unstated: &[0, 2, 3],
    },
    Numbers {
        last: 14,
        unstated: &[2, 3],
    },
];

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
    /// The first header that differs from it.
    other: Option<Description>,
    mixed: Option<Mixed>,
    /// Whether every header has to describe the colours as the first does.
    alike: bool,
}

impl Descriptions {
    pub(crate) fn new(codec: &'static str, headers: Headers) -> Self {
        Self {
            codec,
            headers,
            first: None,
            other: None,
            mixed: None,
            alike: false,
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
        if first != description {
            self.other.get_or_insert(description);
        }
        let against_it = if !first.goes_with(description) {
            Some(description)
        } else if self.alike {
            self.other
        } else {
            None
        };
        if let (Some(other), None) = (against_it, self.mixed) {
            self.mixed = Some(Mixed {
                codec: self.codec,
                headers: self.headers,
                first,
                other,
            });
        }
    }

    /// Takes the description of a header that FFmpeg and another decoder need not both give the same
    /// frames, as one that FFmpeg made up. Every header then has to describe the colours alike, those
    /// before it too.
    pub(crate) fn take_and_require_alike(&mut self, description: Description) {
        self.alike = true;
        self.take(description);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn narrow(colours: [u8; 3]) -> Description {
        Description::SignalType {
            full_range: false,
            colours: Some(colours),
        }
    }

    fn taken(descriptions: &[Description]) -> bool {
        let mut all = Descriptions::new("H.264", SEQUENCE_PARAMETER_SETS);
        for &description in descriptions {
            all.take(description);
        }
        all.check().is_ok()
    }

    #[test]
    fn headers_that_state_each_number_in_which_they_differ_are_read() {
        const HD: Description = Description::SignalType {
            full_range: false,
            colours: Some([1, 1, 1]),
        };
        assert!(taken(&[HD, narrow([6, 6, 6]), narrow([5, 6, 5]), HD]));
        assert!(taken(&[HD, narrow([12, 18, 14])]));
        assert!(taken(&[HD, narrow([4, 4, 0])]));
        // Both leave the primaries open, so every frame gets them from the same place.
        assert!(taken(&[narrow([2, 1, 1]), narrow([2, 6, 6])]));
        for (place, unnamed) in [
            (0, 13),
            (1, 19),
            (2, 15),
            (0, 2),
            (1, 2),
            (2, 2),
            // The reserved numbers.
            (0, 0),
            (1, 0),
            (0, 3),
            (1, 3),
            (2, 3),
        ] {
            let mut colours = [1, 1, 1];
            colours[place] = unnamed;
            assert!(!taken(&[HD, narrow(colours)]), "{colours:?}");
            assert!(!taken(&[narrow(colours), HD]), "{colours:?}");
            assert!(taken(&[narrow(colours), narrow(colours)]), "{colours:?}");
        }
        let full = Description::SignalType {
            full_range: true,
            colours: Some([6, 6, 6]),
        };
        assert!(!taken(&[HD, full]));
        for other in [
            Description::Unread,
            Description::None,
            Description::SignalType {
                full_range: false,
                colours: None,
            },
        ] {
            assert!(!taken(&[HD, other]), "{other}");
            assert!(!taken(&[other, HD]), "{other}");
        }
    }

    #[test]
    fn a_header_that_requires_the_others_alike_goes_with_its_own_description_alone() {
        let other = narrow([6, 6, 6]);
        let mut first = Descriptions::new("H.264", SEQUENCE_PARAMETER_SETS);
        first.take_and_require_alike(narrow([1, 1, 1]));
        assert!(first.check().is_ok());
        first.take(other);
        assert!(first.check().is_err());
        let mut later = Descriptions::new("H.264", SEQUENCE_PARAMETER_SETS);
        later.take(other);
        later.take_and_require_alike(narrow([1, 1, 1]));
        assert!(later.check().is_err());
        // It describes the colours as the first does, and one between them does not.
        let mut between = Descriptions::new("H.264", SEQUENCE_PARAMETER_SETS);
        for colours in [[1, 1, 1], [6, 6, 6]] {
            between.take(narrow(colours));
        }
        assert!(between.check().is_ok());
        between.take_and_require_alike(narrow([1, 1, 1]));
        let mixed = between.check().expect_err("the headers differ");
        assert_eq!((mixed.first, mixed.other), (narrow([1, 1, 1]), other));
    }
}
