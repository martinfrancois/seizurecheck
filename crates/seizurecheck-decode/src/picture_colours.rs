//! The colours of a video that changes them partway: which part has which, and how each picture gets
//! the ones the frames are given in. Why:
//! `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.

use seizurecheck_core::colour::{ColourDescription, Transfer};
use seizurecheck_core::colour_conversion::ColourConversion;
use seizurecheck_core::frame::{BitDepth, Frame, Timestamp};

use crate::error::{DecodeError, Position};

/// The part of a video from one change of the colours to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColourPart {
    /// The colours its pictures are stored in.
    pub colour: ColourDescription,
    /// The time of its first frame.
    pub first: Timestamp,
}

/// The colours of the pictures read so far.
#[derive(Debug)]
pub(crate) struct PictureColours {
    /// The colours of the first picture.
    first: ColourDescription,
    /// The first ones that differ from those.
    other: Option<ColourDescription>,
    /// The colours of the picture read last.
    current: ColourDescription,
    /// The colours the frames are given in.
    frames: ColourDescription,
    bit_depth: BitDepth,
    /// One for each description that differs from that of the frames.
    conversions: Vec<ColourConversion>,
    parts: Vec<ColourPart>,
    /// Whether a picture or the stream is interlaced.
    interlaced: bool,
}

impl PictureColours {
    pub(crate) fn new(
        first: ColourDescription,
        frames: ColourDescription,
        bit_depth: BitDepth,
    ) -> Self {
        Self {
            first,
            other: None,
            current: first,
            frames,
            bit_depth,
            conversions: Vec::new(),
            parts: Vec::new(),
            interlaced: false,
        }
    }

    /// The colours of the first picture.
    pub(crate) fn first(&self) -> ColourDescription {
        self.first
    }

    /// The colours of the picture taken last.
    pub(crate) fn current(&self) -> ColourDescription {
        self.current
    }

    pub(crate) fn parts(&self) -> &[ColourPart] {
        &self.parts
    }

    /// Takes the next picture, which is stored in `colour`, or says why it can't be measured among the
    /// others.
    pub(crate) fn take(
        &mut self,
        colour: ColourDescription,
        interlaced: bool,
        position: Position,
    ) -> Result<(), DecodeError> {
        self.current = colour;
        self.interlaced |= interlaced;
        if colour != self.first {
            self.other.get_or_insert(colour);
        }
        // The two fields of an interlaced picture share their rows with each other, and the way the
        // fields are measured on their own knows one description.
        if let (Some(other), true) = (self.other, self.interlaced) {
            let elsewhere = if colour == self.first {
                other
            } else {
                self.first
            };
            return Err(DecodeError::Differs {
                position,
                property: "the colour description of interlaced video",
                here: colour.to_string(),
                elsewhere: elsewhere.to_string(),
            });
        }
        let known = |conversion: &ColourConversion| conversion.from() == colour;
        if colour != self.frames && !self.conversions.iter().any(known) {
            // Each description is measured with the others written in it, so both ways are needed.
            let refused = |_| changed(self.first, colour, position);
            ColourConversion::new(self.frames, colour, self.bit_depth).map_err(refused)?;
            let conversion =
                ColourConversion::new(colour, self.frames, self.bit_depth).map_err(refused)?;
            self.conversions.push(conversion);
        }
        Ok(())
    }

    /// Notes that the picture taken last is shown at `at`.
    pub(crate) fn note(&mut self, at: Timestamp) {
        if self.parts.last().map(|part| part.colour) != Some(self.current) {
            self.parts.push(ColourPart {
                colour: self.current,
                first: at,
            });
        }
    }

    /// `frame`, the picture taken last, in the colours of the frames.
    pub(crate) fn as_the_frames(&self, frame: Frame) -> Frame {
        match self
            .conversions
            .iter()
            .find(|conversion| conversion.from() == self.current)
        {
            Some(conversion) => conversion.convert(&frame),
            None => frame,
        }
    }
}

/// The error for a change of the colours that no conversion bridges.
fn changed(from: ColourDescription, to: ColourDescription, position: Position) -> DecodeError {
    let (property, from, to) = if from.transfer != to.transfer {
        (
            "the transfer function",
            from.transfer.to_string(),
            to.transfer.to_string(),
        )
    } else if from.primaries != to.primaries && to.transfer != Transfer::SdrVideo {
        (
            "the primaries of a video with another transfer function than that of SDR video",
            from.primaries.to_string(),
            to.primaries.to_string(),
        )
    } else {
        ("the matrix", from.matrix.to_string(), to.matrix.to_string())
    };
    DecodeError::Changed {
        position,
        property,
        from,
        to,
    }
}

#[cfg(test)]
mod tests {
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::BitDepth;

    use super::PictureColours;
    use crate::error::{DecodeError, Position};

    const HD: ColourDescription = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::SdrVideo,
        matrix: Matrix::Bt709,
        range: Range::Narrow,
    };
    const SD: ColourDescription = ColourDescription {
        primaries: Primaries::Bt601Line525,
        matrix: Matrix::Bt601,
        ..HD
    };
    const PQ: ColourDescription = ColourDescription {
        primaries: Primaries::Bt2020,
        transfer: Transfer::Pq,
        matrix: Matrix::Bt2020NonConstant,
        range: Range::Narrow,
    };

    const HERE: Position = Position {
        frame: 5,
        byte: None,
    };

    fn colours(first: ColourDescription) -> PictureColours {
        PictureColours::new(first, first, BitDepth::new(10).expect("10 bits"))
    }

    /// What the error for `then` after `first` names, or `None` where the two are measured together.
    fn refused(first: ColourDescription, then: ColourDescription) -> Option<&'static str> {
        let mut colours = colours(first);
        colours.take(first, false, HERE).expect("the first picture");
        match colours.take(then, false, HERE) {
            Ok(()) => None,
            Err(DecodeError::Changed { property, .. }) => Some(property),
            Err(other) => panic!("{other:?}"),
        }
    }

    #[test]
    fn colours_of_one_transfer_function_are_measured_together() {
        assert_eq!(refused(HD, SD), None);
        assert_eq!(refused(SD, HD), None);
        let full_range = ColourDescription {
            range: Range::Full,
            ..HD
        };
        assert_eq!(refused(HD, full_range), None);
        assert_eq!(refused(HD, PQ), Some("the transfer function"));
        assert_eq!(refused(PQ, HD), Some("the transfer function"));
        let p3 = ColourDescription {
            primaries: Primaries::P3D65,
            ..PQ
        };
        assert_eq!(
            refused(PQ, p3),
            Some("the primaries of a video with another transfer function than that of SDR video")
        );
        let rgb = ColourDescription {
            matrix: Matrix::Identity,
            ..HD
        };
        assert_eq!(refused(HD, rgb), Some("the matrix"));
    }

    #[test]
    fn colours_that_change_in_interlaced_video_are_refused() {
        let differs = |result| {
            matches!(
                result,
                Err(DecodeError::Differs {
                    property: "the colour description of interlaced video",
                    ..
                })
            )
        };
        // Interlaced pictures from the start, from the change on, and only once the colours are back.
        for interlaced in [
            [true, true, true],
            [false, true, true],
            [false, false, true],
        ] {
            let mut colours = colours(HD);
            let results: Vec<bool> = [HD, SD, HD]
                .into_iter()
                .zip(interlaced)
                .map(|(colour, interlaced)| differs(colours.take(colour, interlaced, HERE)))
                .collect();
            assert_eq!(results, [false, interlaced[1], true], "{interlaced:?}");
        }
        let mut colours = colours(HD);
        assert!((0..3).all(|_| colours.take(HD, true, HERE).is_ok()));
    }
}
