//! Random clips made of scenes, for the checks that every way of analysing them agrees.
//!
//! Each scene is a state real video has and an analysis keeps something for: a still picture for
//! longer than the counting window, pure grey, a colour that comes late or goes away, red, slow
//! and fast flashes, cuts, fades, grain, stripes, large and small areas, dense and sparse ones,
//! areas that move, gaps and a change of the frame rate. The seed decides everything, so a clip
//! that fails can be made again.

use std::ops::Range;

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range as Levels, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};

/// Luma and the two chroma samples in 8 bits.
pub type Colour = [u8; 3];

const REDS: [Colour; 4] = [
    [81, 90, 240],
    [55, 105, 190],
    [24, 122, 140],
    [63, 102, 240],
];

/// A weak red, a colour that is no red but close to it, one between the two, and a full red that is
/// far from the second. All are about as bright.
const NEAR_REDS: [[Colour; 4]; 7] = [
    [[90, 127, 215], [126, 96, 140], [123, 88, 156], FULL_RED],
    [[93, 139, 211], [124, 78, 138], [122, 115, 164], FULL_RED],
    [[105, 99, 198], [81, 191, 210], [124, 130, 158], FULL_RED],
    [[99, 133, 204], [125, 79, 134], [121, 128, 167], FULL_RED],
    [[96, 121, 209], [125, 80, 139], [122, 130, 165], FULL_RED],
    [[97, 107, 208], [127, 109, 138], [120, 104, 170], FULL_RED],
    [[85, 144, 217], [125, 84, 140], [121, 93, 167], FULL_RED],
];
const FULL_RED: Colour = [61, 103, 237];

/// A clip and how it is fed in batches.
pub struct Clip {
    pub frames: Vec<Frame>,
    /// The parts in which the frames arrive, in order.
    pub ranges: Vec<Range<usize>>,
    /// The seed and what it chose, to find the clip again.
    pub name: String,
}

/// The seeds that `SEIZURECHECK_SEEDS` names, such as `5000..15000`, or `otherwise`.
pub fn seeds(otherwise: Range<u64>) -> Range<u64> {
    let Ok(seeds) = std::env::var("SEIZURECHECK_SEEDS") else {
        return otherwise;
    };
    let (from, to) = seeds
        .split_once("..")
        .expect("two seeds, as in 5000..15000");
    let seed = |text: &str| text.parse().expect("a seed");
    seed(from)..seed(to)
}

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let limit = u64::try_from(limit).expect("64 bits");
        usize::try_from((self.0 >> 16) % limit).expect("below the limit")
    }

    pub fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    pub fn of<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len())]
    }

    fn luma(&mut self) -> u8 {
        16 + u8::try_from(self.below(220)).expect("8 bits")
    }

    /// A colour, or a grey while the clip has had no colour yet.
    fn colour(&mut self, grey: bool) -> Colour {
        let luma = self.luma();
        match self.below(4) {
            _ if grey => [luma, 128, 128],
            0 => self.of(&REDS),
            1 => [luma, 128, 128],
            2 => [luma, 128, self.of(&[130, 134])],
            _ => {
                let mut chroma = || 64 + u8::try_from(self.below(128)).expect("8 bits");
                [luma, chroma(), chroma()]
            }
        }
    }
}

/// Which 2 by 2 blocks of the picture a scene changes.
#[derive(Clone, Copy)]
pub struct Area {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    /// One in this many blocks of the rectangle, 1 for each.
    pub sparse: usize,
}

impl Area {
    pub fn random(random: &mut Random, columns: usize, rows: usize) -> Self {
        // Areas around a quarter of the picture, the limit of most rule sets, come often.
        let (width, height) = match random.below(5) {
            0 | 1 => (columns, rows),
            2 => (columns / 4 + random.below(3), rows),
            3 => (columns / 2 + random.below(3), rows / 2 + random.below(2)),
            _ => (1 + random.below(columns), 1 + random.below(rows)),
        };
        let (width, height) = (width.min(columns), height.min(rows));
        Self {
            left: random.below(columns - width + 1),
            top: random.below(rows - height + 1),
            width,
            height,
            sparse: random.of(&[1, 1, 1, 2, 3, 4, 7]),
        }
    }

    pub fn holds(self, column: usize, row: usize) -> bool {
        (self.left..self.left + self.width).contains(&column)
            && (self.top..self.top + self.height).contains(&row)
            && (column * 5 + row * 3 + column * row).is_multiple_of(self.sparse)
    }
}

pub struct Picture {
    pub columns: usize,
    pub blocks: Vec<Colour>,
}

impl Picture {
    pub fn change(&mut self, area: Area, mut change: impl FnMut(&mut Colour)) {
        for (index, block) in self.blocks.iter_mut().enumerate() {
            if area.holds(index % self.columns, index / self.columns) {
                change(block);
            }
        }
    }

    pub fn frame(&self, format: FrameFormat, timestamp: Timestamp) -> Frame {
        let plane = |component: usize| self.blocks.iter().map(move |block| block[component]);
        let luma = self.blocks.chunks(self.columns).flat_map(|row| {
            let line = row.iter().flat_map(|block| [block[0]; 2]);
            line.clone().chain(line)
        });
        let subsampling = ChromaSubsampling::Cs420;
        let pixels = if format.bit_depth.bits() == 8 {
            Pixels::PlanarYCbCr8 {
                subsampling,
                y: luma.collect(),
                cb: plane(1).collect(),
                cr: plane(2).collect(),
            }
        } else {
            let deep = |sample: u8| u16::from(sample) << (format.bit_depth.bits() - 8);
            Pixels::PlanarYCbCr {
                subsampling,
                y: luma.map(deep).collect(),
                cb: plane(1).map(deep).collect(),
                cr: plane(2).map(deep).collect(),
            }
        };
        Frame::new(format, timestamp, pixels).expect("a frame of the format")
    }
}

#[derive(Clone, Copy)]
enum Scene {
    Still,
    /// The colour goes away and the picture holds still.
    Grey,
    Cut,
    Fade,
    Flash,
    MovingFlash,
    /// One small area after another changes, each at its own time.
    Scattered,
    /// Squares of the picture change at once, some of them up while others go down.
    Squares,
    /// Gradual changes between two colours, with a hold at each end.
    Ramps,
    /// A weak red, then a colour close to it that comes back, holds and turns into a full red.
    HeldRed,
    Grain,
    Stripes,
}

/// The colours of [`Scene::HeldRed`], one for each frame, with most of them within `second`
/// frames.
fn held_red(random: &mut Random, second: usize) -> Vec<Colour> {
    let [weak, turning, other, full] = random.of(&NEAR_REDS);
    let mut colours = vec![turning];
    for colour in [weak, turning, other] {
        colours.extend(std::iter::repeat_n(colour, 1 + random.below(3)));
    }
    colours.extend(std::iter::repeat_n(
        turning,
        1 + random.below(second.div_ceil(2)),
    ));
    let ramp = 1 + random.below(second.div_ceil(2));
    for step in 1..=ramp {
        let mut mixed = [0; 3];
        for (sample, (&a, &b)) in mixed.iter_mut().zip(turning.iter().zip(&full)) {
            let (a, b) = (usize::from(a), usize::from(b));
            *sample =
                u8::try_from((a * (ramp - step) + b * step) / ramp).expect("between two samples");
        }
        colours.push(mixed);
    }
    for change in 0..4 + random.below(6) {
        let colour = if change % 2 == 0 { turning } else { full };
        colours.extend(std::iter::repeat_n(colour, 1 + random.below(3)));
    }
    colours
}

/// The clip of `seed`, with at most about `longest` frames.
#[expect(
    clippy::too_many_lines,
    reason = "each scene is a few lines, and they share the state of the clip"
)]
pub fn clip(seed: u64, longest: usize) -> Clip {
    const RATES: [u32; 23] = [
        5, 7, 8, 9, 10, 12, 12, 12, 15, 15, 24, 24, 24, 25, 25, 25, 30, 30, 50, 60, 100, 120, 240,
    ];
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    // One in four clips opens like a film in black and white: some grey changes, a still picture
    // and then the first colour, which flashes.
    let opening = random.one_in(4);
    let (width, height) = random.of(&[
        (64, 32),
        (64, 48),
        (128, 32),
        (128, 64),
        (128, 72),
        (200, 32),
        (200, 32),
        (200, 48),
        (200, 48),
        (1920, 16),
        (1920, 32),
    ]);
    let bits = random.of(&[8, 8, 8, 10]);
    let format = FrameFormat {
        width: u32::try_from(width).expect("32 bits"),
        height: u32::try_from(height).expect("32 bits"),
        bit_depth: BitDepth::new(bits).expect("a bit depth"),
        colour: ColourDescription {
            matrix: Matrix::Bt709,
            range: Levels::Narrow,
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
        },
        field_order: FieldOrder::Progressive,
    };
    let rate = if opening {
        random.of(&[24, 24, 25, 30])
    } else {
        random.of(&RATES)
    };
    let times = random.of(&["even", "even", "even", "uneven", "gaps", "another rate"]);
    let frames_of = |tenths: usize| (tenths * usize::try_from(rate).expect("a rate")).div_ceil(10);
    // In two of five other clips the first colour comes after some seconds of grey.
    let grey_until = if opening {
        0
    } else {
        frames_of(random.of(&[0, 0, 0, 30, 60]))
    };
    let grey_until = grey_until.min(longest / 2);
    let (columns, rows) = (width / 2, height / 2);
    let mut picture = Picture {
        columns,
        blocks: vec![[random.luma(), 128, 128]; columns * rows],
    };
    let mut frames = Vec::new();
    // One frame is 12 units of time.
    let time_base = TimeBase::new(1, rate * 12).expect("a rate");
    let (mut pts, mut pace) = (0_i64, 12);
    let mut scenes = 0;
    while frames.len() < longest {
        let grey = frames.len() < grey_until || opening && scenes < 2;
        let part = if opening { scenes } else { 3 };
        scenes += 1;
        let scene = random.of(&[
            Scene::Still,
            Scene::Still,
            Scene::Grey,
            Scene::Cut,
            Scene::Fade,
            Scene::Flash,
            Scene::Flash,
            Scene::Flash,
            Scene::Flash,
            Scene::MovingFlash,
            Scene::Scattered,
            Scene::Squares,
            Scene::Squares,
            Scene::Ramps,
            Scene::Ramps,
            Scene::HeldRed,
            Scene::HeldRed,
            Scene::Grain,
            Scene::Stripes,
        ]);
        // 0.2 to 6 seconds, short ones more often.
        let long = random.below(58) + 1;
        let mut length = frames_of(2 + random.below(long)).max(1);
        let mut area = Area::random(&mut random, columns, rows);
        let whole = Area {
            left: 0,
            top: 0,
            width: columns,
            height: rows,
            sparse: 1,
        };
        let mut colours = [random.colour(grey), random.colour(grey)];
        // From a change at every frame to one in half a second.
        let mut step = 1 + random.below(frames_of(5).max(1));
        let irregular = random.one_in(3);
        let shift = 1 + random.below(columns.div_ceil(8));
        // Which squares of 32 pixels change, and which of them go the other way.
        let squares: Vec<usize> = (0..columns.div_ceil(16) * rows.div_ceil(16))
            .map(|_| random.below(5))
            .collect();
        let square_of =
            |at: usize| squares[at / columns / 16 * columns.div_ceil(16) + at % columns / 16];
        let hold = 1 + random.below(4);
        let scene = match part {
            0 | 2 => {
                if random.below(4) > 0 {
                    // Far enough apart for every rule set to count the change.
                    let tint = if part == 0 {
                        128
                    } else {
                        random.of(&[130, 134, 240])
                    };
                    colours = [[199, 128, tint], [82, 128, tint]];
                }
                area = if random.one_in(3) { area } else { whole };
                step = 1 + random.below(4);
                length = step * (3 + random.below(12));
                Scene::Flash
            }
            1 => {
                // Often about two seconds, so that the changes before it have just left the window.
                let tenths = random.of(&[(12, 50), (18, 10), (18, 10)]);
                length = frames_of(tenths.0 + random.below(tenths.1));
                Scene::Still
            }
            _ => scene,
        };
        let held_red = held_red(&mut random, frames_of(10));
        if matches!(scene, Scene::HeldRed) {
            length = held_red.len();
        }
        let mut held_red = held_red.into_iter();
        let before = picture.blocks.clone();
        match scene {
            Scene::Grey => picture.change(whole, |block| *block = [block[0], 128, 128]),
            Scene::Cut => {
                picture.change(whole, |block| *block = colours[0]);
                picture.change(area, |block| *block = colours[1]);
            }
            _ => {}
        }
        let (mut next_change, mut high) = (0, false);
        for index in 0..length.min(longest + 1 - frames.len().min(longest)) {
            let changes = index == next_change;
            if changes {
                next_change += step + usize::from(irregular && random.one_in(2));
                high = !high;
            }
            let colour = colours[usize::from(high)];
            match scene {
                Scene::Flash if changes => picture.change(area, |block| *block = colour),
                Scene::MovingFlash if changes => {
                    picture.change(area, |block| *block = colour);
                    area.left = (area.left + shift) % (columns - area.width + 1);
                }
                Scene::Squares if changes => {
                    for (at, block) in picture.blocks.iter_mut().enumerate() {
                        match square_of(at) {
                            0 => {}
                            1 | 2 => *block = colours[usize::from(!high)],
                            _ => *block = colour,
                        }
                    }
                }
                Scene::Ramps => {
                    // Up for `step` frames, a hold, down for as many, and a hold.
                    let at = index % (2 * (step + hold));
                    let up = if at < step + hold {
                        (at + 1).min(step)
                    } else {
                        step - (at - step - hold + 1).min(step)
                    };
                    let mut mixed = [0; 3];
                    for (sample, (&a, &b)) in
                        mixed.iter_mut().zip(colours[0].iter().zip(&colours[1]))
                    {
                        let (a, b) = (usize::from(a), usize::from(b));
                        *sample = u8::try_from((a * (step - up) + b * up) / step)
                            .expect("between two samples");
                    }
                    picture.change(area, |block| *block = mixed);
                }
                Scene::HeldRed => {
                    let colour = held_red.next().expect("a colour for each frame");
                    if index == 0 {
                        // Black starts the red changes of a pixel anew.
                        picture.change(area, |block| *block = [16, 128, 128]);
                    } else {
                        picture.change(area, |block| *block = colour);
                    }
                }
                Scene::Scattered if changes => {
                    let spot = Area::random(&mut random, columns, rows);
                    picture.change(spot, |block| *block = colour);
                }
                Scene::Fade => {
                    let mut blocks = before.iter();
                    picture.change(whole, |block| {
                        let from = blocks.next().expect("a block");
                        for (sample, (&a, &b)) in block.iter_mut().zip(from.iter().zip(&colours[0]))
                        {
                            let (a, b) = (usize::from(a), usize::from(b));
                            let mixed = (a * (length - index - 1) + b * (index + 1)) / length;
                            *sample = u8::try_from(mixed).expect("between two samples");
                        }
                    });
                }
                Scene::Grain => {
                    let mut blocks = before.iter();
                    let mut noise = random.below(usize::MAX >> 32);
                    picture.change(whole, |block| {
                        noise = (noise * 1_103_515_245 + 12_345) % (1 << 31);
                        let grain = u8::try_from((noise >> 16) % 7).expect("a small number");
                        let from = blocks.next().expect("a block");
                        block[0] = from[0].saturating_add(grain).clamp(19, 238) - 3;
                    });
                }
                Scene::Stripes => {
                    let period = 2 + shift % 7;
                    for (at, block) in picture.blocks.iter_mut().enumerate() {
                        let bar = (at / columns + if high { index } else { 0 }) / period;
                        *block = colours[bar % 2];
                    }
                }
                _ => {}
            }
            frames.push(picture.frame(format, Timestamp { pts, time_base }));
            pts += match times {
                "uneven" => 1 + i64::try_from(random.below(24)).expect("small"),
                "gaps" if random.one_in(60) => {
                    12 * i64::from(rate) * i64::try_from(1 + random.below(3)).expect("small")
                }
                _ => pace,
            };
        }
        if times == "another rate" && random.one_in(3) {
            pace = random.of(&[6, 12, 18, 30, 72]);
        }
    }
    let mut ranges = Vec::new();
    let mut from = 0;
    while from < frames.len() {
        let long = random.of(&[2, 60, 60, 400]);
        let to = frames.len().min(from + 1 + random.below(long));
        ranges.push(from..to);
        from = to;
    }
    let name = format!(
        "seed {seed}: {width} by {height}, {bits} bit, {rate} fps, {times} times, {} frames, {}",
        frames.len(),
        if opening {
            "a grey opening".to_owned()
        } else {
            format!("grey until {grey_until}")
        }
    );
    Clip {
        frames,
        ranges,
        name,
    }
}
