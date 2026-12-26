//! Clips of stripes, for the checks that every way of analysing patterns agrees.

use std::iter;

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range as Levels, Transfer};
use seizurecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, TimeBase, Timestamp};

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

/// Stripes of 4 blocks that slide by 2 blocks a frame. The light ones pulse, and every other one
/// is lighter than its neighbours. Many of those levels lie above 160 cd/m² and differ by about
/// half the least change that is a step, so ITU-R and NHK/JBA have to find the same neighbours
/// before the video has a change that only NHK/JBA counts.
pub fn uneven(seed: u64) -> Clip {
    const LIGHT: [u8; 6] = [201, 212, 216, 219, 222, 228];
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let rate = random.of(&[24, 25, 30, 50, 60]);
    let (columns, rows) = (160, 90);
    let grey = vec![[60, 128, 128]; columns * rows];
    let mut picture = Picture {
        columns,
        blocks: grey.clone(),
    };
    let mut frames = Vec::new();
    hold(&mut frames, &picture, rate, rate / 2);
    let light = random.of(&LIGHT);
    let lower = light - 6 - u8::try_from(random.below(24)).expect("below 24");
    let above = [light, lower].map(|luma| luma + u8::try_from(random.below(8)).expect("below 8"));
    let (upright, pulse) = (random.one_in(2), 1 + random.below(6));
    for index in 0..rate + random.below(rate) {
        let low = index / pulse % 2;
        let levels = [[light, lower][low], above[low]];
        for (at, block) in picture.blocks.iter_mut().enumerate() {
            let along = if upright { at % columns } else { at / columns } + 2 * index;
            let luma = match along / 4 % 4 {
                0 => levels[0],
                2 => levels[1],
                _ => 40,
            };
            *block = [luma, 128, 128];
        }
        hold(&mut frames, &picture, rate, 1);
    }
    picture.blocks = grey;
    hold(&mut frames, &picture, rate, rate / 2);
    Clip {
        ranges: iter::once(0..frames.len()).collect(),
        name: format!(
            "uneven stripes {seed}: {light} and {lower}, others {above:?}, {rate} fps, {} frames",
            frames.len()
        ),
        frames,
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
