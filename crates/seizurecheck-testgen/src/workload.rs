//! Generated pictures that make the analysis work: still, flashing, red, noisy and panning
//! frames at any size and bit depth, as full-range R'G'B' or narrow-range Y'CbCr code values.
//!
//! The speed example of `seizurecheck-core` measures the analysis on them, and the tests pin the
//! digest of the analysis of them, so that a change meant to make the analysis faster can be
//! shown to change no result on content that Trace's test media do not cover. The pictures are
//! not test definitions: no verdict is expected of them.

/// What a frame shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// The same grey in every frame: no transition anywhere.
    Still,
    /// Black and white frames in turn: every pixel has a luminance transition in every frame.
    Flashing,
    /// Black and red frames in turn: every pixel has a luminance transition and a red
    /// transition in every frame.
    FlashingRed,
    /// Code values from a random number generator, new in every frame.
    Noise,
    /// Squares of random greys that move sideways by [`PAN_STEP`] pixels per frame, like a
    /// camera pan: transitions where the edges of the squares pass.
    Pan,
    /// The four pictures above that change, one in each quarter of the frame: flashing at the
    /// top left, flashing red at the top right, noise at the bottom left and the pan at the
    /// bottom right.
    Quarters,
}

impl Picture {
    /// The picture's name in a few words.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::Flashing => "flashing",
            Self::FlashingRed => "flashing red",
            Self::Noise => "noise",
            Self::Pan => "pan",
            Self::Quarters => "quarters",
        }
    }
}

/// The side of a square of one grey in the pan.
pub const BLOCK: usize = 32;

/// How far the pan travels per frame, in pixels: 120 pixels a second at 30 frames
/// per second, a slow pan.
pub const PAN_STEP: usize = 4;

/// How the code values of a picture are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// R'G'B' over the whole range of the bit depth, as an image file decodes to.
    Rgb,
    /// Narrow-range Y'CbCr with the luma weights of ITU-R BT.709.
    YCbCrBt709,
    /// Narrow-range Y'CbCr with the luma weights of ITU-R BT.2020.
    YCbCrBt2020,
}

/// The code values a picture is drawn with at one bit depth and encoding.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    encoding: Encoding,
    black: [u16; 3],
    white: [u16; 3],
    red: [u16; 3],
    /// The lowest and highest code value of each component.
    span: [(u16, u16); 3],
}

impl Palette {
    /// The palette of code values with `bits` bits per sample, 8 to 16.
    ///
    /// # Panics
    ///
    /// When `bits` is outside 8 to 16.
    #[must_use]
    pub fn new(bits: u8, encoding: Encoding) -> Self {
        assert!((8..=16).contains(&bits), "a bit depth of 8 to 16");
        let scale = 1_u16 << (bits - 8);
        let max = u16::MAX >> (16 - bits);
        // The red primary in Y'CbCr: Y' = Kr, Cb = -Kr / (2 (1 - Kb)) and Cr = 1/2, on the 219
        // and 224 steps of 8-bit narrow range, with the weights in units of 1/10,000. Deeper bit
        // depths take these 8-bit code values shifted up, so their red is the 8-bit one and not
        // the exact primary.
        let (red_weight, blue_weight): (u32, u32) = match encoding {
            Encoding::Rgb => {
                return Self {
                    encoding,
                    black: [0; 3],
                    white: [max; 3],
                    red: [max, 0, 0],
                    span: [(0, max); 3],
                };
            }
            Encoding::YCbCrBt709 => (2_126, 722),
            Encoding::YCbCrBt2020 => (2_627, 593),
        };
        let eight_bit = |value: u32| u16::try_from(value).expect("an 8-bit code value") * scale;
        let red_luma = 16 + (219 * red_weight + 5_000) / 10_000;
        let red_cb =
            128 - (224 * red_weight + (10_000 - blue_weight)) / (2 * (10_000 - blue_weight));
        let zero = eight_bit(128);
        Self {
            encoding,
            black: [eight_bit(16), zero, zero],
            white: [eight_bit(235), zero, zero],
            red: [eight_bit(red_luma), eight_bit(red_cb), eight_bit(240)],
            span: [
                (eight_bit(16), eight_bit(235)),
                (eight_bit(16), eight_bit(240)),
                (eight_bit(16), eight_bit(240)),
            ],
        }
    }

    /// A grey of the level `random` picks.
    fn random_grey(&self, random: &mut Random) -> [u16; 3] {
        let [(low, high), ..] = self.span;
        self.grey(random.between(low, high))
    }

    /// The grey halfway between black and white.
    fn middle_grey(&self) -> [u16; 3] {
        let [(low, high), ..] = self.span;
        self.grey(low + (high - low) / 2)
    }

    /// The grey whose first component is `level`.
    fn grey(&self, level: u16) -> [u16; 3] {
        match self.encoding {
            Encoding::Rgb => [level; 3],
            Encoding::YCbCrBt709 | Encoding::YCbCrBt2020 => [level, self.black[1], self.black[2]],
        }
    }
}

/// A xorshift generator, so that every run draws the same frames.
#[derive(Clone, Debug)]
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value from `low` to `high`, both included.
    fn between(&mut self, low: u16, high: u16) -> u16 {
        let step = self.next() % (u64::from(high - low) + 1);
        low + u16::try_from(step).expect("a step within a u16 span")
    }
}

/// Draws the frames of one picture, one after the other.
#[derive(Clone, Debug)]
pub struct Workload {
    picture: Picture,
    width: usize,
    height: usize,
    palette: Palette,
    random: Random,
    /// The grey of each square of the pan, row by row, with one square more per
    /// row than the frame holds, so that the pan never runs out of squares.
    squares: Vec<[u16; 3]>,
    /// The number of squares in each row of `squares`.
    squares_per_row: usize,
    /// The number of the next frame, from 0.
    next: usize,
}

impl Workload {
    /// Frames of `width` by `height` pixels that show `picture` in the code values of
    /// `palette`.
    #[must_use]
    pub fn new(picture: Picture, width: usize, height: usize, palette: Palette) -> Self {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let squares_per_row = width.div_ceil(BLOCK) + 1;
        let squares = (0..height.div_ceil(BLOCK) * squares_per_row)
            .map(|_| palette.random_grey(&mut random))
            .collect();
        Self {
            picture,
            width,
            height,
            palette,
            random,
            squares,
            squares_per_row,
            next: 0,
        }
    }

    /// The code values of every pixel of the next frame, row by row from the top left.
    pub fn next_frame(&mut self) -> Vec<[u16; 3]> {
        let frame = self.next;
        self.next += 1;
        let mut pixels = Vec::with_capacity(self.width * self.height);
        for row in 0..self.height {
            for column in 0..self.width {
                let picture = match self.picture {
                    Picture::Quarters => match (column < self.width / 2, row < self.height / 2) {
                        (true, true) => Picture::Flashing,
                        (false, true) => Picture::FlashingRed,
                        (true, false) => Picture::Noise,
                        (false, false) => Picture::Pan,
                    },
                    picture => picture,
                };
                pixels.push(self.pixel(picture, frame, column, row));
            }
        }
        pixels
    }

    fn pixel(&mut self, picture: Picture, frame: usize, column: usize, row: usize) -> [u16; 3] {
        let palette = &self.palette;
        let even = frame.is_multiple_of(2);
        match picture {
            Picture::Still => palette.middle_grey(),
            Picture::Flashing => {
                if even {
                    palette.black
                } else {
                    palette.white
                }
            }
            Picture::FlashingRed => {
                if even {
                    palette.black
                } else {
                    palette.red
                }
            }
            Picture::Noise => palette
                .span
                .map(|(low, high)| self.random.between(low, high)),
            Picture::Pan => {
                let square = ((column + frame * PAN_STEP) / BLOCK) % self.squares_per_row;
                self.squares[(row / BLOCK) * self.squares_per_row + square]
            }
            Picture::Quarters => unreachable!("a quarter shows one of the other pictures"),
        }
    }
}

/// Planes of 4:2:0 Y'CbCr from one Y'CbCr colour per pixel: luma per pixel, and per two by two
/// pixels the chroma of the top left one. An odd width or height gives the last column or row a
/// chroma sample of its own.
#[must_use]
pub fn planes_420(pixels: &[[u16; 3]], width: usize, height: usize) -> [Vec<u16>; 3] {
    let cw = width.div_ceil(2);
    let ch = height.div_ceil(2);
    let mut y = Vec::with_capacity(pixels.len());
    for pixel in pixels {
        y.push(pixel[0]);
    }
    let mut cb = Vec::with_capacity(cw * ch);
    let mut cr = Vec::with_capacity(cw * ch);
    for row in 0..ch {
        let base = 2 * row * width;
        for column in 0..cw {
            let pixel = pixels[base + 2 * column];
            cb.push(pixel[1]);
            cr.push(pixel[2]);
        }
    }
    [y, cb, cr]
}

/// The luma of a frame of a clip that takes the pattern search for two rule sets at once through
/// all its steps, as narrow-range code values, row by row. On a light ground stand:
///
/// - level bars over a quarter of the frame, exactly the area limit. Dark and light change places
///   every 8 frames, and the dark changes by one code value with every frame.
/// - two thin columns with the same bars, too thin for a pattern. A first estimate counts them, so
///   it goes over the limit.
/// - a patch of two bright halves, which only NHK/JBA can tell apart. Without it the two rule sets
///   can't differ, and nothing is compared. The patch must never change: it is the only part that
///   could hold a pattern and stands still longer than the result of an earlier frame can take.
///
/// Every rule set passes it, so an analysis reads it to its end. For a frame of 320 by 180 or
/// 640 by 360.
///
/// The tests of the shared pattern scan use it, in `seizurecheck-core` and in `seizurecheck-cli`.
/// Why: `docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md`.
#[must_use]
pub fn reversing_bars(width: usize, height: usize, frame: usize) -> Vec<u8> {
    const BARS: usize = 15;
    let bar = height / (BARS + 3);
    let top = bar * 3 / 2;
    let quarter = 48..48 + width * 3 / 10;
    let turned = frame / 8 % 2 == 1;
    let dark = if frame.is_multiple_of(2) { 100 } else { 101 };
    let mut luma = Vec::with_capacity(width * height);
    for row in 0..height {
        let odd = row
            .checked_sub(top)
            .filter(|inside| *inside < bar * BARS)
            .map(|inside| inside / bar % 2 == 1);
        for column in 0..width {
            let thin = [17, 49].contains(&(width - column));
            luma.push(match odd {
                Some(odd) if quarter.contains(&column) || thin => {
                    if odd == turned {
                        dark
                    } else {
                        165
                    }
                }
                _ if row + bar >= height && column < 16 => 235,
                _ if row + bar >= height && column < 32 => 217,
                _ => 225,
            });
        }
    }
    luma
}
