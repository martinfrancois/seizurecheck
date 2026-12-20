//! H.264 streams coded as field pictures that start at a recovery point, written bit by bit.
//!
//! x264 writes interlaced frames and no field pictures, so `examples/fixture_sources.rs` writes
//! these streams itself and `tests/fixtures/generate.sh` copies them into the fixtures. Every
//! macroblock stores its samples as they are (`I_PCM`), and every sample of a field has one level,
//! so [`Stream::levels`] knows the frames without a decoder.

/// A stream of frames coded as a top and a bottom field picture each. The first field is an I
/// picture behind a recovery point message with the exact match flag, and all the others are P
/// pictures. Its first frame has the number 1, as a recording cut out of a longer stream can start:
/// a decoder sees no gap in the frame numbers before it.
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    /// How many frames the stream has.
    pub frames: u8,
    /// How many reference frames the stream keeps. Each P field lists every field of them, so
    /// the lists of the first fields name pictures from before the start.
    pub reference_frames: u32,
    /// The field that is missing: its frame, counted from 0, and its parity, 0 for the top field.
    pub without: Option<(u8, u8)>,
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
    /// The levels of luma of the top and the bottom field of each frame, for those with both.
    pub fn levels(self) -> Vec<(u8, u8)> {
        (0..self.frames)
            .filter(|&frame| self.without.is_none_or(|(lacking, _)| lacking != frame))
            .map(|frame| (level(frame, 0), level(frame, 1)))
            .collect()
    }

    /// The bytes of the stream.
    pub fn bytes(self) -> Vec<u8> {
        let mut bytes = [self.sequence_set(), picture_set(), recovery_point()].concat();
        for frame in 0..self.frames {
            for parity in [0, 1] {
                if self.without != Some((frame, parity)) {
                    bytes.extend(self.field(frame, parity));
                }
            }
        }
        bytes
    }

    fn sequence_set(self) -> Vec<u8> {
        Bits::default()
            // Main profile, level 3.0, set 0, frame numbers of 4 bits, order counts of 8 bits.
            .put(77, 8)
            .put(0, 8)
            .put(30, 8)
            .unsigned(0)
            .unsigned(0)
            .unsigned(0)
            .unsigned(4)
            .unsigned(self.reference_frames)
            .put(0, 1)
            .unsigned(MACROBLOCKS - 1)
            .unsigned(0)
            // Field pictures, no frames with macroblocks of both kinds, 8 by 8 inference, no crop.
            .put(0, 1)
            .put(0, 1)
            .put(1, 1)
            .put(0, 1)
            // Of the usability information, the timing of 25 frames a second and the pictures a
            // decoder holds back, none.
            .put(1, 1)
            .put(0, 4)
            .put(1, 1)
            .put(0x0101_0101, 32)
            .put(50 * 0x0101_0101, 32)
            .put(1, 1)
            .put(0, 3)
            .put(1, 1)
            .put(1, 1)
            .unsigned(0)
            .unsigned(0)
            .unsigned(10)
            .unsigned(10)
            .unsigned(0)
            .unsigned(self.reference_frames)
            .unit(0x67)
    }

    /// The field picture of one parity, 0 for the top field, of a frame counted from 0.
    fn field(self, frame: u8, parity: u8) -> Vec<u8> {
        let first = frame == 0 && parity == 0;
        let slice_type = if first { 7 } else { 5 };
        let mut bits = Bits::default()
            .unsigned(0)
            .unsigned(slice_type)
            .unsigned(0)
            .put(u32::from(frame + 1) % 16, 4)
            .put(1, 1)
            .put(u32::from(parity), 1)
            .put(u32::from(2 * frame + parity), 8);
        if !first {
            // The number of fields in the list, less one, and no other order of them. The top field
            // of its own frame takes the place of a frame, so a bottom field lists one field fewer.
            bits = bits
                .put(1, 1)
                .unsigned(2 * self.reference_frames - 1 - u32::from(parity))
                .put(0, 1);
        }
        // No memory management operations, and the quantiser of the picture set.
        bits = bits.put(0, 1).unsigned(0);
        for _ in 0..MACROBLOCKS {
            bits = if first {
                bits.unsigned(25)
            } else {
                // No macroblock skipped before this one, and an intra macroblock in a P slice.
                bits.unsigned(0).unsigned(30)
            }
            .aligned();
            for _ in 0..256 {
                bits = bits.put(u32::from(level(frame, parity)), 8);
            }
            for _ in 0..128 {
                bits = bits.put(128, 8);
            }
        }
        bits.unit(if first { 0x61 } else { 0x41 })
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
        without: None,
    };
    vec![
        ("h264-field-pictures-from-a-recovery-point", whole),
        (
            "damaged-h264-field-pictures-field-lost-at-the-start",
            Stream {
                without: Some((1, 1)),
                ..whole
            },
        ),
        (
            "damaged-h264-field-pictures-top-field-lost-at-the-start",
            Stream {
                without: Some((1, 0)),
                ..whole
            },
        ),
        (
            "damaged-h264-field-pictures-field-lost-later",
            Stream {
                reference_frames: 1,
                without: Some((5, 1)),
                ..whole
            },
        ),
    ]
}
