//! H.264 streams coded as field pictures, or with other order counts than an encoder writes, bit by bit.
//!
//! x264 writes interlaced frames and no field pictures, never starts the order count again without
//! an IDR picture and always states how far its pictures are out of order, so
//! `examples/fixture_sources.rs` writes these streams itself and `tests/fixtures/generate.sh` copies them into the fixtures. Every
//! macroblock stores its samples as they are (`I_PCM`), and every sample of a field has one level,
//! so [`Stream::levels`] knows the frames without a decoder.

/// Where a stream starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// At an I picture behind a recovery point message with the exact match flag. Its frame has the
    /// number 1, as a recording cut out of a longer stream can start: a decoder sees no gap in the
    /// frame numbers before it.
    RecoveryPoint,
    /// At an IDR picture.
    Idr,
}

/// The pictures of a stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictures {
    /// Each frame is a top and a bottom field picture, and other frames depend on it. Each P field
    /// lists every field the stream keeps, so the lists of the first fields name pictures from
    /// before a recovery point.
    Fields,
    /// Rounds of four frames, each picture with one reference: two of field pictures, one of field
    /// pictures that no other frame depends on, and one coded as a single picture.
    Mixed,
    /// Each frame is one picture with one reference, and other frames depend on it.
    Frames,
}

/// A stream of frames, whose first picture is an I picture and all the others P pictures, but for those
/// after a second field that leaves them no reference.
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    /// How many frames the stream has.
    pub frames: u8,
    /// How many reference frames the stream keeps.
    pub reference_frames: u32,
    pub start: Start,
    pub pictures: Pictures,
    /// The fields that are missing: the frame of each, counted from 0, and its parity, 0 for the top
    /// field.
    pub without: &'static [(u8, u8)],
    /// The frame, coded as one picture, that marks every earlier picture as unused for reference: the
    /// order count and the frame numbers start again at it. The pictures up to it have order counts
    /// above those of all the others.
    pub restart: Option<u8>,
    /// Other order counts, for a stream of frames coded as one picture each.
    pub order: Option<Order>,
    /// How far apart the frame numbers of two frames are, for a stream of frames coded as one picture
    /// each that states no order counts and may skip frame numbers. Its pictures are shown in the
    /// order they are decoded in.
    pub apart: Option<u32>,
}

/// The order of the pictures of a stream.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    /// The order count each picture states, in the order of the stream.
    pub counts: &'static [u8],
    /// How many pictures the stream says are at most out of order (`max_num_reorder_frames`), if it
    /// says so.
    pub depth: Option<u32>,
    /// The picture that no other one depends on.
    pub unused: Option<u8>,
    pub fields: Option<FieldPair>,
}

/// The frame of a stream of frames that is coded as two field pictures, a top one and a bottom one with
/// the next order count.
#[derive(Clone, Copy, Debug)]
pub struct FieldPair {
    pub frame: u8,
    /// The parity of the field that marks every earlier picture as unused, where the frame does so.
    pub marks: u8,
    /// Whether the bottom field has the number of the frame also where the top one marks every earlier
    /// picture as unused, which gives the frame the number 0.
    pub keeps_the_number: bool,
}

/// The macroblocks of a field: one row of this many, so a frame has 32 lines.
const MACROBLOCKS: u32 = 4;
/// The width and the height of a frame in pixels.
pub const SIZE: (usize, usize) = (MACROBLOCKS as usize * 16, 32);

/// Bits of a unit, most significant first.
#[derive(Default)]
struct Bits(Vec<bool>);

impl Bits {
    fn put(mut self, value: u32, bits: u32) -> Self {
        self.0
            .extend((0..bits).rev().map(|bit| (value >> bit) & 1 == 1));
        self
    }

    /// An Exp-Golomb code, `ue(v)`.
    fn unsigned(self, value: u32) -> Self {
        let bits = 32 - (value + 1).leading_zeros();
        self.put(0, bits - 1).put(value + 1, bits)
    }

    fn aligned(mut self) -> Self {
        self.0.resize(self.0.len().next_multiple_of(8), false);
        self
    }

    /// The unit with its start code, its header byte and its stop bit. No unit written here needs
    /// a byte that keeps start codes out, which `unit` checks.
    fn unit(self, header: u8) -> Vec<u8> {
        let bits = self.put(1, 1).aligned().0;
        let mut unit = vec![0, 0, 0, 1, header];
        unit.extend(bits.chunks(8).map(|byte| {
            byte.iter()
                .fold(0, |byte, &bit| (byte << 1) | u8::from(bit))
        }));
        assert!(
            !unit[4..]
                .windows(3)
                .any(|bytes| matches!(bytes, [0, 0, 0..=3])),
            "a unit holds a start code"
        );
        unit
    }
}

impl Stream {
    /// The levels of luma of the top and the bottom field of each frame, for those with both, in the
    /// order they are shown in.
    pub fn levels(self) -> Vec<(u8, u8)> {
        let mut frames: Vec<u8> = (0..self.frames)
            .filter(|&frame| self.without.iter().all(|&(lacking, _)| lacking != frame))
            .collect();
        // The pictures before one that starts the count again are shown before it, and the others
        // after it.
        let restart = self.restart.unwrap_or(0);
        frames.sort_by_key(|&frame| (frame.cmp(&restart), self.count(frame, None)));
        frames
            .into_iter()
            .map(|frame| (level(frame, 0), level(frame, 1)))
            .collect()
    }

    /// The order count that the picture of a frame states.
    fn count(self, frame: u8, parity: Option<u8>) -> u8 {
        if let Some(order) = self.order {
            // The top field has the count 0 once it marked every earlier picture as unused.
            return if parity == Some(1) && self.restarts_at(frame, 0) {
                1
            } else {
                order.counts[usize::from(frame)] + parity.unwrap_or(0)
            };
        }
        match self.restart {
            Some(restart) if frame > restart => 2 * (frame - restart),
            Some(_) => 60 + 2 * frame,
            None => 2 * frame + parity.unwrap_or(0),
        }
    }

    /// Whether the field of this parity of a frame coded as two field pictures marks every earlier
    /// picture as unused.
    fn restarts_at(self, frame: u8, parity: u8) -> bool {
        self.restart == Some(frame) && self.pair(frame).is_some_and(|pair| pair.marks == parity)
    }

    /// The frame as a pair of field pictures of a stream of frames, if it is one.
    fn pair(self, frame: u8) -> Option<FieldPair> {
        self.order
            .and_then(|order| order.fields)
            .filter(|pair| pair.frame == frame)
    }

    /// Whether a frame is coded as one picture.
    fn one_picture(self, frame: u8) -> bool {
        match self.pictures {
            Pictures::Fields => false,
            Pictures::Mixed => frame % 4 == 3,
            Pictures::Frames => self.pair(frame).is_none(),
        }
    }

    /// Whether other frames depend on a frame.
    fn reference(self, frame: u8) -> bool {
        let unused = self.order.and_then(|order| order.unused);
        unused != Some(frame) && (self.pictures != Pictures::Mixed || frame % 4 != 2)
    }

    /// Whether no whole frame is left for a frame to refer to. A second field that marks every earlier
    /// picture as unused leaves only itself, so the pictures up to the next frame that others depend
    /// on are I pictures.
    fn without_a_reference(self, frame: u8) -> bool {
        self.restart.is_some_and(|restart| {
            self.restarts_at(restart, 1)
                && restart < frame
                && !(restart + 1..frame).any(|between| self.reference(between))
        })
    }

    /// The frame number of a frame: one more than that of the last frame others depend on.
    fn number(self, frame: u8) -> u32 {
        if let Some(apart) = self.apart {
            return apart * u32::from(frame) % 16;
        }
        // A frame that starts the numbers again counts as number 0 for those after it.
        let restarted = self.restart.filter(|&restart| restart < frame);
        let before = (restarted.unwrap_or(0)..frame).filter(|&earlier| self.reference(earlier));
        let first = u32::from(restarted.is_none() && self.start == Start::RecoveryPoint);
        (first + u32::try_from(before.count()).expect("at most 255 frames")) % 16
    }

    /// The bytes of the stream.
    pub fn bytes(self) -> Vec<u8> {
        let mut bytes = [self.sequence_set(), picture_set()].concat();
        if self.start == Start::RecoveryPoint {
            bytes.extend(recovery_point());
        }
        for frame in 0..self.frames {
            if self.one_picture(frame) {
                bytes.extend(self.picture(frame, None));
                continue;
            }
            for parity in [0, 1] {
                if !self.without.contains(&(frame, parity)) {
                    bytes.extend(self.picture(frame, Some(parity)));
                }
            }
        }
        bytes
    }

    fn sequence_set(self) -> Vec<u8> {
        let depth = match self.order {
            Some(order) => order.depth,
            None => self.apart.is_none().then_some(0),
        };
        // Main profile, level 3.0, set 0 and frame numbers of 4 bits.
        let bits = Bits::default()
            .put(77, 8)
            .put(0, 8)
            .put(30, 8)
            .unsigned(0)
            .unsigned(0);
        // Order counts of 8 bits, or the order of decoding.
        let bits = match self.apart {
            None => bits.unsigned(0).unsigned(4),
            Some(_) => bits.unsigned(2),
        };
        let bits = bits
            .unsigned(self.reference_frames)
            .put(u32::from(self.apart.is_some()), 1)
            .unsigned(MACROBLOCKS - 1)
            .unsigned(0)
            // Field pictures, no frames with macroblocks of both kinds, 8 by 8 inference, no crop.
            .put(0, 1)
            .put(0, 1)
            .put(1, 1)
            .put(0, 1)
            // Of the usability information, the timing of 25 frames a second and how many pictures a
            // decoder holds back.
            .put(1, 1)
            .put(0, 4)
            .put(1, 1)
            .put(0x0101_0101, 32)
            .put(50 * 0x0101_0101, 32)
            .put(1, 1)
            .put(0, 3)
            .put(u32::from(depth.is_some()), 1);
        depth
            .into_iter()
            .fold(bits, |bits, depth| {
                bits.put(1, 1)
                    .unsigned(0)
                    .unsigned(0)
                    .unsigned(10)
                    .unsigned(10)
                    .unsigned(depth)
                    .unsigned(self.reference_frames)
            })
            .unit(0x67)
    }

    /// A picture of a frame counted from 0: the field of one parity, 0 for the top field, or the
    /// frame as a whole.
    fn picture(self, frame: u8, parity: Option<u8>) -> Vec<u8> {
        let first = frame == 0 && parity != Some(1);
        let idr = first && self.start == Start::Idr;
        let intra = first || self.without_a_reference(frame);
        let slice_type = if intra { 7 } else { 5 };
        let counts_as_0 = parity == Some(1)
            && self.restarts_at(frame, 0)
            && self.pair(frame).is_some_and(|pair| !pair.keeps_the_number);
        let number = if counts_as_0 { 0 } else { self.number(frame) };
        let mut bits = Bits::default()
            .unsigned(0)
            .unsigned(slice_type)
            .unsigned(0)
            .put(number, 4);
        bits = match parity {
            Some(parity) => bits.put(1, 1).put(u32::from(parity), 1),
            None => bits.put(0, 1),
        };
        if idr {
            bits = bits.unsigned(0);
        }
        if self.apart.is_none() {
            bits = bits.put(u32::from(self.count(frame, parity)), 8);
        }
        if !intra {
            // The number of fields in the list, less one, and no other order of them. Where it holds
            // every field the stream keeps, the top field of its own frame takes the place of a
            // frame, so a bottom field lists one field fewer.
            let listed = match self.pictures {
                Pictures::Fields => {
                    2 * self.reference_frames - 1 - u32::from(parity.expect("a field picture"))
                }
                Pictures::Mixed | Pictures::Frames => 0,
            };
            bits = bits.put(1, 1).unsigned(listed).put(0, 1);
        }
        // No memory management operations, where the picture is one others depend on, but for the
        // one that marks every earlier picture as unused, number 5.
        if idr {
            bits = bits.put(0, 2);
        } else if self.restart == Some(frame)
            && parity.is_none_or(|parity| self.restarts_at(frame, parity))
        {
            bits = bits.put(1, 1).unsigned(5).unsigned(0);
        } else if self.reference(frame) {
            bits = bits.put(0, 1);
        }
        // The quantiser of the picture set.
        bits = bits.unsigned(0);
        let rows = if parity.is_some() { 1 } else { 2 };
        for _ in 0..rows * MACROBLOCKS {
            bits = if intra {
                bits.unsigned(25)
            } else {
                // No macroblock skipped before this one, and an intra macroblock in a P slice.
                bits.unsigned(0).unsigned(30)
            }
            .aligned();
            for line in 0..16 {
                let level = level(frame, parity.unwrap_or(line % 2));
                for _ in 0..16 {
                    bits = bits.put(u32::from(level), 8);
                }
            }
            for _ in 0..128 {
                bits = bits.put(128, 8);
            }
        }
        bits.unit(match (idr, first, self.reference(frame)) {
            (true, ..) => 0x65,
            (false, true, _) => 0x61,
            (false, false, true) => 0x41,
            (false, false, false) => 0x01,
        })
    }
}

/// The level of luma of a field, another for each field.
fn level(frame: u8, parity: u8) -> u8 {
    40 + 8 * frame + 4 * parity
}

fn picture_set() -> Vec<u8> {
    Bits::default()
        // Set 0 for sequence set 0, no arithmetic coding, one slice group, one reference in each
        // list, no weights, and the quantisers.
        .unsigned(0)
        .unsigned(0)
        .put(0, 2)
        .unsigned(0)
        .unsigned(0)
        .unsigned(0)
        .put(0, 3)
        .unsigned(0)
        .unsigned(0)
        .unsigned(0)
        .put(0, 3)
        .unit(0x68)
}

/// A recovery point message with a recovery frame count of 0 and the exact match flag.
fn recovery_point() -> Vec<u8> {
    Bits::default()
        .put(6, 8)
        .put(1, 8)
        .unsigned(0)
        .put(1, 1)
        .put(0, 3)
        // The bits that fill the message up to a whole byte.
        .put(1, 1)
        .put(0, 2)
        .unit(0x06)
}

/// The streams of the fixtures: the name of each without its extension, and the stream.
pub fn fixtures() -> Vec<(&'static str, Stream)> {
    let whole = Stream {
        frames: 8,
        reference_frames: 4,
        start: Start::RecoveryPoint,
        pictures: Pictures::Fields,
        without: &[],
        restart: None,
        order: None,
        apart: None,
    };
    let restart_at = |frame| Stream {
        frames: 12,
        pictures: Pictures::Frames,
        restart: Some(frame),
        ..whole
    };
    // Frames 2 and 6 are ones no other frame depends on, and frames 3 and 7 one picture each.
    let mixed = Stream {
        frames: 10,
        start: Start::Idr,
        pictures: Pictures::Mixed,
        ..whole
    };
    let mixed_without = |without| Stream { without, ..mixed };
    let mut streams = out_of_order(whole);
    streams.extend([
        (
            "h264-order-count-starts-again-at-the-first-picture",
            restart_at(0),
        ),
        (
            "h264-order-count-starts-again-at-the-second-picture",
            restart_at(1),
        ),
        ("h264-field-pictures-from-a-recovery-point", whole),
        (
            "damaged-h264-field-pictures-field-lost-at-the-start",
            Stream {
                without: &[(1, 1)],
                ..whole
            },
        ),
        (
            "damaged-h264-field-pictures-top-field-lost-at-the-start",
            Stream {
                without: &[(1, 0)],
                ..whole
            },
        ),
        (
            "damaged-h264-field-pictures-field-lost-later",
            Stream {
                reference_frames: 1,
                without: &[(5, 1)],
                ..whole
            },
        ),
        (
            "damaged-h264-field-pictures-two-fields-lost-around-number-0",
            Stream {
                frames: 18,
                // The frames with the numbers 15 and 0.
                without: &[(14, 1), (15, 0)],
                ..whole
            },
        ),
        ("h264-field-and-frame-pictures", mixed),
        (
            "damaged-h264-field-and-frame-pictures-without-a-second-field",
            mixed_without(&[(4, 1)]),
        ),
        (
            "damaged-h264-field-and-frame-pictures-without-a-first-field",
            mixed_without(&[(4, 0)]),
        ),
        (
            "damaged-h264-field-and-frame-pictures-without-a-second-field-nothing-depends-on",
            mixed_without(&[(6, 1)]),
        ),
        (
            "damaged-h264-field-and-frame-pictures-without-a-first-field-nothing-depends-on",
            mixed_without(&[(6, 0)]),
        ),
        (
            "damaged-h264-field-and-frame-pictures-without-the-last-field",
            mixed_without(&[(9, 1)]),
        ),
    ]);
    streams
}

/// The streams of pictures with order counts of their own, each with what `whole` says of the rest.
fn out_of_order(whole: Stream) -> Vec<(&'static str, Stream)> {
    let ordered = |counts: &'static [u8], depth, restart, unused| Stream {
        frames: u8::try_from(counts.len()).expect("few pictures"),
        start: Start::Idr,
        pictures: Pictures::Frames,
        restart,
        order: Some(Order {
            counts,
            depth,
            unused,
            fields: None,
        }),
        ..whole
    };
    // The third frame starts the order count again in one of its fields.
    let in_a_field = |counts: &'static [u8], unused, marks, keeps_the_number| Stream {
        order: Some(Order {
            counts,
            depth: Some(1),
            unused,
            fields: Some(FieldPair {
                frame: 2,
                marks,
                keeps_the_number,
            }),
        }),
        ..ordered(counts, None, Some(2), None)
    };
    let in_the_first: &[u8] = &[0, 2, 4, 2, 4, 6, 8, 10];
    let apart = |apart| Stream {
        frames: 12,
        start: Start::Idr,
        pictures: Pictures::Frames,
        apart: Some(apart),
        ..whole
    };
    // The picture at 2 comes after 15 or 16 pictures that are shown later.
    let late_by_15: &[u8] = &[
        0, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 2, 34, 36, 38,
    ];
    let late_by_16: &[u8] = &[
        0, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 2, 36, 38, 40,
    ];
    // The pictures at 18 and 14 have to wait for the one at 12.
    let deeper: &[u8] = &[0, 2, 4, 6, 8, 10, 18, 14, 12, 16, 20, 22, 24];
    vec![
        (
            "h264-picture-15-places-late",
            ordered(late_by_15, None, None, None),
        ),
        (
            "h264-picture-16-places-late",
            ordered(late_by_16, None, None, None),
        ),
        (
            "h264-order-count-starts-again-in-a-second-field-half-a-turn-away",
            in_a_field(&[0, 64, 130, 2, 4, 6, 8, 10], Some(3), 1, false),
        ),
        (
            "h264-order-count-starts-again-in-a-second-field-below-a-picture-before",
            in_a_field(&[0, 64, 40, 2, 4, 6, 8, 10], Some(3), 1, false),
        ),
        (
            "h264-order-count-starts-again-in-a-first-field",
            in_a_field(in_the_first, None, 0, false),
        ),
        (
            "damaged-h264-order-count-starts-again-in-a-first-field-and-the-second-keeps-its-number",
            in_a_field(in_the_first, None, 0, true),
        ),
        ("h264-frame-numbers-start-again-from-zero", apart(2)),
        ("h264-frame-numbers-skip-the-zero", apart(3)),
        (
            "h264-pictures-further-out-of-order-later-without-a-limit",
            ordered(deeper, None, None, None),
        ),
        (
            "h264-pictures-further-out-of-order-later",
            ordered(deeper, Some(2), None, None),
        ),
        (
            "h264-pictures-further-out-of-order-than-stated",
            ordered(deeper, Some(1), None, None),
        ),
        (
            "h264-order-count-starts-again-below-a-picture-before",
            ordered(&[0, 66, 64, 2, 4, 6, 8, 10], Some(0), Some(2), None),
        ),
        (
            "h264-order-count-starts-again-half-a-turn-away",
            ordered(
                &[0, 60, 120, 130, 2, 4, 6, 8, 10],
                Some(0),
                Some(3),
                Some(4),
            ),
        ),
    ]
}
