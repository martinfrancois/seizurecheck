//! Clips of stripes, for the checks that every way of analysing patterns agrees.

use std::iter;

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range as Levels, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};

use crate::scenes::{Area, Clip, Picture, Random};

/// Still and moving stripes, dark ones and bright ones, between plain greys. For every rule set
/// but NHK/JBA, the darker stripes of a pattern have to be below 160 cd/m². So NHK/JBA counts
/// patterns that ITU-R does not, and its pattern detector separates from ITU-R's at the first of
/// them. Most stripes last about half a second, the time a pattern has to be on screen. Some
/// pictures also have other stripes that stay.
pub fn random(seed: u64) -> Clip {
    const BRIGHT: [[u8; 2]; 5] = [
        BRIGHT_STRIPES,
        [215, 235],
        [212, 233],
        [214, 230],
        [217, 240],
    ];
    const DARK: [[u8; 2]; 5] = [[40, 120], [16, 235], [60, 200], [100, 160], [150, 235]];
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let (width, height) = random.of(&[(128, 64), (200, 48), (256, 128), (320, 180)]);
    let rate = random.of(&[24, 25, 30, 50, 60]);
    let (columns, rows) = (width / 2, height / 2);
    let whole = Area {
        left: 0,
        top: 0,
        width: columns,
        height: rows,
        sparse: 1,
    };
    let mut frames = Vec::new();
    for _ in 0..=random.below(3) {
        let plain = random.of(&[16, 40, 60, 60, 120, 225]);
        let mut picture = Picture {
            columns,
            blocks: vec![[plain, 128, 128]; columns * rows],
        };
        hold(&mut frames, &picture, rate, random.below(2 * rate));
        let lumas = |random: &mut Random| {
            if random.one_in(3) {
                random.of(&DARK)
            } else {
                random.of(&BRIGHT)
            }
        };
        if random.one_in(4) {
            let part = Area {
                width: columns / 4 + random.below(columns / 2),
                ..whole
            };
            let bar = 2 + random.below(3);
            stripe(
                &mut picture,
                part,
                lumas(&mut random),
                random.one_in(2),
                bar,
                0,
            );
        }
        let area = if random.one_in(3) {
            Area {
                sparse: 1,
                ..Area::random(&mut random, columns, rows)
            }
        } else {
            whole
        };
        let lumas = lumas(&mut random);
        let upright = random.one_in(2);
        let bar = 2 + random.below(3);
        // From 0.4 to 1.2 seconds. One in three patterns moves or changes over.
        let length = rate * (4 + random.below(9)) / 10;
        let step = if random.one_in(3) {
            1 + random.below(bar)
        } else {
            0
        };
        let pause = 1 + random.below(4);
        for index in 0..length.div_ceil(pause) {
            stripe(&mut picture, area, lumas, upright, bar, index * step);
            let length = pause.min(length - index * pause);
            hold(&mut frames, &picture, rate, length);
        }
        picture.change(area, |block| *block = [plain, 128, 128]);
        hold(&mut frames, &picture, rate, random.below(rate));
    }
    let name = format!(
        "stripes {seed}: {width} by {height}, {rate} fps, {} frames",
        frames.len()
    );
    let ranges = iter::once(0..frames.len()).collect();
    Clip {
        frames,
        ranges,
        name,
    }
}

/// Stripes that move by 1 to 4 blocks a frame, across the whole picture or inside a rectangle on
/// plain grey, and change between two pairs of lumas every few frames. Plain grey comes before and
/// after.
pub fn pulsing(seed: u64) -> Clip {
    const PAIRS: [[u8; 2]; 6] = [
        [40, 120],
        [16, 235],
        [60, 200],
        [100, 160],
        [120, 40],
        [215, 235],
    ];
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let (width, height) = random.of(&[(128, 64), (200, 48), (256, 128), (320, 180)]);
    let rate = random.of(&[24, 25, 30, 50, 60]);
    let (columns, rows) = (width / 2, height / 2);
    let mut frames = Vec::new();
    for _ in 0..=random.below(2) {
        let plain = random.of(&[16, 60, 120, 225]);
        let mut picture = Picture {
            columns,
            blocks: vec![[plain, 128, 128]; columns * rows],
        };
        hold(&mut frames, &picture, rate, 1 + random.below(rate));
        let area = if random.one_in(2) {
            Area {
                left: 0,
                top: 0,
                width: columns,
                height: rows,
                sparse: 1,
            }
        } else {
            Area {
                sparse: 1,
                ..Area::random(&mut random, columns, rows)
            }
        };
        let mut pairs = [random.of(&PAIRS), random.of(&PAIRS)];
        while pairs[0] == pairs[1] {
            pairs[1] = random.of(&PAIRS);
        }
        let upright = random.one_in(2);
        let bar = 2 + random.below(6);
        // Stripes that move by their own width only swap places, or stand still.
        let step = loop {
            let step = 1 + random.below(4);
            if !step.is_multiple_of(bar) {
                break step;
            }
        };
        let pulse = 1 + random.below(8);
        for index in 0..rate / 2 + random.below(2 * rate) {
            let lumas = pairs[index / pulse % 2];
            stripe(&mut picture, area, lumas, upright, bar, index * step);
            hold(&mut frames, &picture, rate, 1);
        }
        picture.change(area, |block| *block = [plain, 128, 128]);
        hold(&mut frames, &picture, rate, random.below(rate));
    }
    let name = format!(
        "pulsing stripes {seed}: {width} by {height}, {rate} fps, {} frames",
        frames.len()
    );
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name,
    }
}

/// What happens to stripes while they stand still, before they move again.
#[derive(Clone, Copy, Debug)]
pub enum Rest {
    /// Nothing.
    Plain,
    /// Light and dark change places once, this many frames before the stripes move.
    Swap(usize),
    /// A plain band of `band` rows goes down through each `cell` rows once, a band in each frame,
    /// and ends this many frames before the stripes move.
    Sweep {
        cell: usize,
        band: usize,
        before: usize,
    },
    /// The stripes and others beside them take turns of this many frames, with an empty frame
    /// between the turns. Most tiles are then empty for long enough, and one frame has no stripes
    /// at all, so a second reading may start late.
    Turns(usize),
}

/// Two patterns with plain grey between them, for a second reading that starts late.
///
/// The first covers much of the picture only once its first frames have left the recent frames, so
/// it waits for the second reading to the end. The second moves, rests for longer than a late start
/// looks back, and moves on or back while stripes beside it move to and fro. A tile keeps the way
/// its stripes moved for as long as it shows any. So only a reading that knows the first move can
/// say whether the pattern changed direction, unless the stripes were away in between.
#[derive(Clone, Copy, Debug)]
pub struct Rested {
    /// The size of the picture in blocks.
    pub size: (usize, usize),
    pub rate: usize,
    pub lumas: [u8; 2],
    /// The width of a stripe in blocks.
    pub bar: usize,
    /// How many frames the stripes take to move by one block.
    pub slow: usize,
    /// How long the first pattern is small.
    pub alone: usize,
    /// The part of the width that the resting stripes and those beside them cover, in percent.
    pub shares: [usize; 2],
    pub moving: usize,
    pub rest: usize,
    pub how: Rest,
    /// Whether the stripes move back after the rest. After [`Rest::Turns`] they move there and
    /// back, and this gives the first way.
    pub returns: bool,
    /// How long they move after the rest.
    pub last: usize,
    /// How long after the rest the stripes beside them show.
    pub later: usize,
}

impl Rested {
    fn random(random: &mut Random) -> Self {
        let rate = random.of(&[24, 25, 25, 30]);
        let (how, rarely) = match random.below(7) {
            0 | 1 => (Rest::Plain, true),
            2 | 3 => (Rest::Swap(20 + random.below(90)), false),
            4 => (Rest::Turns(rate * 11 / 20 + 1 + random.below(6)), false),
            _ => {
                let (cell, band) = random.of(&[(4, 1), (6, 1), (8, 1), (8, 2), (45, 1), (45, 2)]);
                let before = random.below(80);
                (Rest::Sweep { cell, band, before }, false)
            }
        };
        Self {
            size: (480, 45),
            rate,
            lumas: random.of(&[[40, 120], [50, 130], [60, 140]]),
            bar: 5 + random.below(5),
            slow: 1 + random.below(3),
            alone: 270 + random.below(40),
            shares: [18 + random.below(7), 9 + random.below(8)],
            moving: 20 + random.below(rate),
            rest: 400 + random.below(rate),
            how,
            returns: random.one_in(4) == rarely,
            last: rate + random.below(rate),
            later: 1 + random.below(4),
        }
    }

    pub fn clip(self) -> Clip {
        let (columns, rows) = self.size;
        let mut picture = Picture {
            columns,
            blocks: vec![[0, 128, 128]; columns * rows],
        };
        let mut frames = Vec::new();
        // The grey changes a little from frame to frame, because the second reading starts only at
        // a frame that repeats nothing.
        let mut show = |parts: &[(usize, usize, usize)], band: Option<(usize, usize, usize)>| {
            let grey = 60 + u8::from(!frames.len().is_multiple_of(2));
            picture.blocks.fill([grey, 128, 128]);
            for &(left, width, shift) in parts {
                let area = Area {
                    left: columns * left / 100,
                    top: 0,
                    width: columns * width / 100,
                    height: rows,
                    sparse: 1,
                };
                stripe(&mut picture, area, self.lumas, true, self.bar, shift);
            }
            if let Some((cell, band, first)) = band {
                for (index, block) in picture.blocks.iter_mut().enumerate() {
                    if (first..first + band).contains(&(index / columns % cell)) {
                        *block = [grey, 128, 128];
                    }
                }
            }
            hold(&mut frames, &picture, self.rate, 1);
        };
        for index in 0..self.alone + self.rate / 2 + 6 {
            let width = if index < self.alone { 18 } else { 60 };
            show(&[(0, width, index / 2)], None);
        }
        for _ in 0..2 * self.rate {
            show(&[], None);
        }
        let [own, beside] = self.shares;
        let far = 4 * self.bar * (self.moving + self.last);
        for index in 0..self.moving {
            show(&[(0, own, far + index / self.slow)], None);
        }
        let mut at = far + self.moving / self.slow;
        for left in (0..self.rest).rev() {
            let (mut parts, mut band) = (vec![(0, own, at)], None);
            match self.how {
                Rest::Swap(before) if left == before => at += self.bar,
                Rest::Sweep {
                    cell,
                    band: height,
                    before,
                } => {
                    let step = left.checked_sub(before).map(|left| left * height);
                    band = step
                        .filter(|&first| first < cell)
                        .map(|first| (cell, height, first));
                }
                Rest::Turns(away) if left >= self.rate => {
                    let turn = left % (2 * (away + 1));
                    if turn == away || turn == 2 * away + 1 {
                        parts.clear();
                    } else if turn < away {
                        parts = vec![(own, beside, far)];
                    }
                }
                Rest::Plain | Rest::Swap(_) | Rest::Turns(_) => {}
            }
            show(&parts, band);
        }
        for index in 1..=self.last {
            // After turns, no earlier move counts, so the stripes move there and back.
            let moved = match self.how {
                Rest::Turns(_) => index.min(self.last - index) / self.slow,
                _ => index / self.slow,
            };
            let shift = if self.returns { at - moved } else { at + moved };
            let mut parts = vec![(0, own, shift)];
            if index > self.later {
                parts.push((own, beside, far + index / 4 % 2 * self.bar));
            }
            show(&parts, None);
        }
        for _ in 0..self.rate {
            show(&[], None);
        }
        Clip {
            ranges: iter::once(0..frames.len()).collect(),
            frames,
            name: format!("{self:?}"),
        }
    }
}

/// Stripes of `bits` bits that move one way, rest and move back while others beside them move to and
/// fro. They never leave the picture, and twice they cover enough of it for a second reading: just
/// before the rest and just after it. That reading may start anew in the rest only at a frame
/// without a pattern, and there is none.
pub fn deep_colour_that_rests(bits: u8) -> Clip {
    const COLUMNS: usize = 240;
    const ROWS: usize = 24;
    const BAR: usize = 4;
    const LAST: usize = 30;
    let format = FrameFormat {
        width: 480,
        height: 48,
        bit_depth: BitDepth::new(bits).expect("a bit depth"),
        colour: ColourDescription {
            matrix: Matrix::Bt709,
            range: Levels::Narrow,
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 25).expect("a rate");
    let mut frames = Vec::new();
    // Each part is the first column, the width in percent of the picture and the shift. The grey
    // changes a little from frame to frame, because a second reading starts only at a frame that
    // repeats nothing.
    let mut show = |parts: &[(usize, usize, usize)]| {
        let grey = 60 + u8::from(!frames.len().is_multiple_of(2));
        let mut picture = Picture {
            columns: COLUMNS,
            blocks: vec![[grey, 128, 128]; COLUMNS * ROWS],
        };
        for &(left, share, shift) in parts {
            let area = Area {
                left: COLUMNS * left / 100,
                top: 0,
                width: COLUMNS * share / 100,
                height: ROWS,
                sparse: 1,
            };
            stripe(&mut picture, area, [40, 120], true, BAR, shift);
        }
        let pts = i64::try_from(frames.len()).expect("a short clip");
        frames.push(picture.frame(format, Timestamp { pts, time_base }));
    };
    for _ in 0..60 {
        show(&[]);
    }
    let far = 2 * BAR * LAST;
    for index in 0..318 {
        let share = if index < 300 { 18 } else { 60 };
        show(&[(0, share, far + index / 2)]);
    }
    let at = far + 318 / 2;
    for _ in 0..230 {
        show(&[(0, 22, at)]);
    }
    for index in 1..=LAST {
        let parts = [(0, 22, at - index / 2), (22, 12, index / 4 % 2 * BAR)];
        show(if index > 1 { &parts } else { &parts[..1] });
    }
    for _ in 0..25 {
        show(&[]);
    }
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name: format!("stripes of {bits} bits that rest between two moves"),
    }
}

/// Random [`Rested`] clips.
pub fn rested(seed: u64) -> Clip {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let mut clip = Rested::random(&mut random).clip();
    clip.name = format!("rested stripes {seed}: {}", clip.name);
    clip
}

/// Still upright stripes 32 pixels wide, wider than a tile, on black for 12 frames before and after.
/// The light ones have a luma of 180 for `rising` frames, then 235 and at last 218 for one frame
/// each. They cover 40% of the width and `rows` rows. With `ends`, the clip ends with them.
pub fn light_that_steps_down(rising: usize, rows: usize, ends: bool) -> Clip {
    const RATE: usize = 25;
    let (columns, height) = (480, 270);
    let mut picture = Picture {
        columns,
        blocks: vec![[16, 128, 128]; columns * height],
    };
    let black = picture.blocks.clone();
    let area = Area {
        left: 0,
        top: 0,
        width: 192,
        height: rows / 2,
        sparse: 1,
    };
    let mut frames = Vec::new();
    hold(&mut frames, &picture, RATE, 12);
    for (light, length) in [(180, rising), (235, 1), (218, 1)] {
        stripe(&mut picture, area, [16, light], true, 16, 0);
        hold(&mut frames, &picture, RATE, length);
    }
    if !ends {
        picture.blocks = black;
        hold(&mut frames, &picture, RATE, RATE);
    }
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name: format!("light stripes that step down after {rising} frames, {rows} rows, {ends}"),
    }
}

/// Still level stripes two rows wide over 29.6% of a black picture for half a second. In the frame
/// before the last, the light ones step down from 200 to about 135 cd/m². In the last one, their two
/// rows are at about 165 and 200 cd/m². For ITU-R that is one level, for NHK/JBA the rows differ
/// too much to have one.
pub fn light_rows_that_part() -> Clip {
    const WIDTH: usize = 480;
    const HEIGHT: usize = 270;
    let format = FrameFormat {
        width: 480,
        height: 270,
        bit_depth: BitDepth::new(8).expect("a bit depth"),
        colour: ColourDescription {
            matrix: Matrix::Bt709,
            range: Levels::Narrow,
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 25).expect("a rate");
    let frames: Vec<Frame> = (0..25)
        .map(|pts| {
            let light = match pts {
                0..12 => [16, 16],
                12..23 => [235, 235],
                23 => [202, 202],
                _ => [218, 235],
            };
            let luma = |row: usize| match row % 4 {
                part @ 2..4 if row < 80 => light[part - 2],
                _ => 16,
            };
            let chroma = vec![128; WIDTH * HEIGHT / 4];
            let pixels = Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y: (0..HEIGHT)
                    .flat_map(|row| iter::repeat_n(luma(row), WIDTH))
                    .collect(),
                cb: chroma.clone(),
                cr: chroma,
            };
            Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame")
        })
        .collect();
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name: "light rows that part".to_owned(),
    }
}

/// Steps of 16 pixels, dark and light in turn, that move to and fro by one pixel in the upper third
/// of the picture. Their rows are flat, with five or six edges each. When the steps rest, a pattern
/// without flat rows comes below them. Fine stripes in a corner, no two pairs of them alike, stay
/// throughout.
pub fn steps_that_move() -> Clip {
    const WIDTH: usize = 960;
    const HEIGHT: usize = 544;
    const DARK: usize = 60;
    const LIGHT: usize = 200;
    // The greys before, the steps that move, the pattern below them and the greys after.
    const PARTS: [usize; 4] = [22, 20, 29, 10];
    let format = FrameFormat {
        width: 960,
        height: 544,
        bit_depth: BitDepth::new(8).expect("a bit depth"),
        colour: ColourDescription {
            matrix: Matrix::Bt709,
            range: Levels::Narrow,
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 25).expect("a rate");
    let code = |level: usize| u8::try_from(level).expect("a code value");
    let step = |row: usize, column: usize| {
        let light = (column / 16 * 2 + row / 16 * 9) / 18 % 2 == 1;
        if light { LIGHT } else { DARK }
    };
    // No picture repeats the one before.
    let grey = |number: usize| vec![code(DARK + number % 2); WIDTH * HEIGHT];
    let picture = |number: usize, shift: usize, below: bool| -> Vec<u8> {
        (0..WIDTH * HEIGHT)
            .map(|at| (at / WIDTH, at % WIDTH))
            .map(|(row, column)| match (row, column) {
                (0..176, _) => step(row + shift, column + shift),
                (176..272, _) if below => step(row, column) + (row * 7 + column / 5) % 5,
                (543, _) if column == number * 4 => DARK + 3,
                (496..543, 0..120) => 30 + 40 * (1 - column / 8 % 2) + column / 16 * 9,
                _ => DARK,
            })
            .map(code)
            .collect()
    };
    let mut lumas: Vec<Vec<u8>> = (0..PARTS[0]).map(grey).collect();
    lumas.extend((0..PARTS[1]).map(|number| {
        let shift = usize::from(!(3..6).contains(&(number % 8)));
        picture(number, shift, false)
    }));
    lumas.extend((0..PARTS[2]).map(|number| picture(number, 0, true)));
    lumas.extend((0..PARTS[3]).map(grey));
    // One corner has a colour, as a picture in grey alone takes another way.
    let cb: Vec<u8> = (0..WIDTH * HEIGHT / 4)
        .map(|at| (at / (WIDTH / 2), at % (WIDTH / 2)))
        .map(|(row, column)| {
            if row >= 256 && column >= 464 {
                150
            } else {
                128
            }
        })
        .collect();
    let frames: Vec<Frame> = (0..)
        .zip(lumas)
        .map(|(pts, y)| {
            let pixels = Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y,
                cb: cb.clone(),
                cr: vec![128; cb.len()],
            };
            Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame")
        })
        .collect();
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name: "steps that move".to_owned(),
    }
}

/// Still stripes wider than a tile over 26% to 39% of the picture, dark ones that stay and light
/// ones that change every few frames, mostly between levels above 160 cd/m². The dark stripes learn
/// that the pattern pulses only from the tiles beside them.
pub fn wide_pulsing(seed: u64) -> Clip {
    const FIRST: [u8; 3] = [120, 180, 200];
    const NEXT: [u8; 6] = [180, 218, 218, 226, 235, 235];
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let (width, height) = random.of(&[(480, 270), (640, 360)]);
    let rate = random.of(&[24, 25, 30, 50]);
    let (columns, rows) = (width / 2, height / 2);
    let mut picture = Picture {
        columns,
        blocks: vec![[16, 128, 128]; columns * rows],
    };
    let black = picture.blocks.clone();
    let mut frames = Vec::new();
    for _ in 0..=random.below(2) {
        let upright = random.one_in(2);
        let share = 26 + random.below(14);
        let (across, down) = if upright {
            (columns, rows * share / 100)
        } else {
            (columns * share / 100, rows)
        };
        let area = Area {
            left: 0,
            top: 0,
            width: across,
            height: down,
            sparse: 1,
        };
        let bar = 8 + random.below(5);
        hold(&mut frames, &picture, rate, 1 + random.below(rate));
        // The pattern has to be there for about half a second before it counts.
        let mut length = rate * 2 / 5 + random.below(rate / 5);
        let mut light = random.of(&FIRST);
        for _ in 0..2 + random.below(4) {
            stripe(&mut picture, area, [16, light], upright, bar, 0);
            hold(&mut frames, &picture, rate, length);
            length = 1 + random.below(3);
            light = random.of(&NEXT);
        }
        picture.blocks.clone_from(&black);
        hold(&mut frames, &picture, rate, random.below(2 * rate));
    }
    let name = format!(
        "wide pulsing stripes {seed}: {width} by {height}, {rate} fps, {} frames",
        frames.len()
    );
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name,
    }
}

/// Both are above 160 cd/m².
const BRIGHT_STRIPES: [u8; 2] = [218, 235];

/// Dark grey for a second, bright still stripes for `shown` frames and the grey again.
pub fn bright(rate: usize, shown: usize) -> Clip {
    let (columns, rows) = (160, 90);
    let mut picture = Picture {
        columns,
        blocks: vec![[60, 128, 128]; columns * rows],
    };
    let grey = picture.blocks.clone();
    let mut frames = Vec::new();
    hold(&mut frames, &picture, rate, rate);
    let whole = Area {
        left: 0,
        top: 0,
        width: columns,
        height: rows,
        sparse: 1,
    };
    stripe(&mut picture, whole, BRIGHT_STRIPES, true, 4, 0);
    hold(&mut frames, &picture, rate, shown);
    picture.blocks = grey;
    hold(&mut frames, &picture, rate, rate);
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name: format!("bright stripes for {shown} frames at {rate} fps"),
    }
}

/// Level stripes 16,400 pixels wide whose edges go over a level between light and dark, for half a
/// second between plain grey. A dark stripe has five rows with its edges, a light one 27. For
/// NHK/JBA the edge lies at the level between, about 177 cd/m², for ITU-R a row later, at the first
/// one below 160 cd/m².
pub fn soft_edged() -> Clip {
    const WIDTH: usize = 16_400;
    const HEIGHT: usize = 256;
    let format = FrameFormat {
        width: 16_400,
        height: 256,
        bit_depth: BitDepth::new(8).expect("a bit depth"),
        colour: ColourDescription {
            matrix: Matrix::Bt709,
            range: Levels::Narrow,
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 25).expect("a rate");
    let stripes: Vec<u8> = (0..HEIGHT)
        .flat_map(|row| {
            let luma = match row % 32 {
                1 | 5 => 224,
                2..=4 => 215,
                _ => 235,
            };
            iter::repeat_n(luma, WIDTH)
        })
        .collect();
    let grey = vec![60; stripes.len()];
    let frames: Vec<Frame> = (0..18)
        .map(|pts| {
            let shown = (2..16).contains(&pts);
            let chroma = vec![128; stripes.len() / 4];
            let pixels = Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y: if shown { &stripes } else { &grey }.clone(),
                cb: chroma.clone(),
                cr: chroma,
            };
            Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame")
        })
        .collect();
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        frames,
        name: "stripes with soft edges in a very wide picture".to_owned(),
    }
}

/// Adds `picture` to `frames` `length` times, at `rate` frames per second.
fn hold(frames: &mut Vec<Frame>, picture: &Picture, rate: usize, length: usize) {
    let side = |blocks: usize| u32::try_from(2 * blocks).expect("32 bits");
    let format = FrameFormat {
        width: side(picture.columns),
        height: side(picture.blocks.len() / picture.columns),
        bit_depth: BitDepth::new(8).expect("a bit depth"),
        colour: ColourDescription {
            matrix: Matrix::Bt709,
            range: Levels::Narrow,
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, u32::try_from(rate).expect("a rate")).expect("a rate");
    for _ in 0..length {
        let pts = i64::try_from(frames.len()).expect("a short clip");
        frames.push(picture.frame(format, Timestamp { pts, time_base }));
    }
}

/// Fills `area` with grey stripes of two lumas, each `bar` blocks wide and moved by `shift`.
fn stripe(
    picture: &mut Picture,
    area: Area,
    lumas: [u8; 2],
    upright: bool,
    bar: usize,
    shift: usize,
) {
    for (index, block) in picture.blocks.iter_mut().enumerate() {
        let (column, row) = (index % picture.columns, index / picture.columns);
        if area.holds(column, row) {
            let along = if upright { column } else { row } + shift;
            *block = [lumas[along / bar % 2], 128, 128];
        }
    }
}
