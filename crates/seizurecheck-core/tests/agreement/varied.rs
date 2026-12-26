//! The clips of `scenes.rs` with what fast code for whole blocks and rows has to tell apart:
//! frames shown again, grey frames between coloured ones, codes below black and above white,
//! dark parts, flat rows beside mixed ones, very wide pictures, full range and R'G'B' input. Then
//! four kinds of clips of their own: flashes that cross the picture, quick ones, ones just around
//! a limit, and ones whose colour turns more than twice a cycle.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range as Levels, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};

use super::scenes::{self, Area, Clip, Colour, Picture, Random};

/// The most frames of a very wide clip. Its frames then hold about 140 MB at most, less than those
/// of the largest other clips.
const LONGEST_WIDE: usize = 40;

/// One picture in 4:2:0 with even sides.
struct Planes {
    width: usize,
    y: Vec<u16>,
    cb: Vec<u16>,
    cr: Vec<u16>,
}

impl Planes {
    fn of(frame: &Frame) -> Self {
        let wide = |plane: &[u8]| plane.iter().copied().map(u16::from).collect();
        let (y, cb, cr) = match frame.pixels() {
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => (wide(y), wide(cb), wide(cr)),
            Pixels::PlanarYCbCr { y, cb, cr, .. } => (y.clone(), cb.clone(), cr.clone()),
            Pixels::PackedRgb(_) => unreachable!("the scenes are Y'CbCr"),
        };
        let width = usize::try_from(frame.format().width).expect("a width");
        Self { width, y, cb, cr }
    }

    /// Repeats the picture to the right until it is `width` samples wide.
    fn widen(&mut self, width: usize) {
        let to = |plane: &mut Vec<u16>, from: usize, width: usize| {
            *plane = plane
                .chunks(from)
                .flat_map(|row| row.iter().copied().cycle().take(width))
                .collect();
        };
        to(&mut self.y, self.width, width);
        to(&mut self.cb, self.width / 2, width / 2);
        to(&mut self.cr, self.width / 2, width / 2);
        self.width = width;
    }

    /// Adds 16 rows of one colour above or below the picture.
    fn add_flat(&mut self, colour: [u16; 3], above: bool) {
        for (plane, sample, samples) in [
            (&mut self.y, colour[0], self.width * 16),
            (&mut self.cb, colour[1], self.width / 2 * 8),
            (&mut self.cr, colour[2], self.width / 2 * 8),
        ] {
            let at = if above { 0 } else { plane.len() };
            plane.splice(at..at, std::iter::repeat_n(sample, samples));
        }
    }

    /// R'G'B' of the same range, by the BT.709 matrix in whole numbers.
    fn rgb(&self, scale: u16, highest: u16) -> Vec<u16> {
        let signed = |sample: u16, zero: u16| i64::from(sample) - i64::from(zero * scale);
        let highest = i64::from(highest);
        let black = i64::from(16 * scale);
        self.y
            .iter()
            .enumerate()
            .flat_map(|(at, &y)| {
                let (column, row) = (at % self.width, at / self.width);
                let chroma = row / 2 * (self.width / 2) + column / 2;
                let y = signed(y, 16) * 1_000;
                let cb = signed(self.cb[chroma], 128) * 219 / 224;
                let cr = signed(self.cr[chroma], 128) * 219 / 224;
                let parts = [y + 1_575 * cr, y - 187 * cb - 468 * cr, y + 1_856 * cb];
                parts.map(|part| {
                    let code = (part / 1_000 + black).clamp(0, highest);
                    u16::try_from(code).expect("a code value")
                })
            })
            .collect()
    }

    fn into_pixels(self, eight: bool) -> Pixels {
        let subsampling = ChromaSubsampling::Cs420;
        let Self { y, cb, cr, .. } = self;
        if !eight {
            return Pixels::PlanarYCbCr {
                subsampling,
                y,
                cb,
                cr,
            };
        }
        let bytes = |plane: Vec<u16>| {
            let byte = |sample| u8::try_from(sample).expect("8 bits");
            plane.into_iter().map(byte).collect()
        };
        Pixels::PlanarYCbCr8 {
            subsampling,
            y: bytes(y),
            cb: bytes(cb),
            cr: bytes(cr),
        }
    }
}

/// Rows of one colour, which can change over with another.
struct Flat {
    colours: [[u16; 3]; 2],
    /// The frames each colour stays, or none for rows that never change.
    hold: Option<usize>,
    /// The frames between which the colours change over. The first change comes [`Self::hold`]
    /// frames after the first of them.
    changes: [usize; 2],
    above: bool,
}

impl Flat {
    fn random(random: &mut Random, scale: u16, frames: usize) -> Self {
        const COLOURS: [[u16; 3]; 10] = [
            [16, 128, 128],
            [17, 128, 128],
            [40, 128, 128],
            [126, 128, 128],
            [131, 128, 128],
            [200, 128, 128],
            [235, 128, 128],
            [63, 102, 240],
            [81, 90, 240],
            [126, 96, 140],
        ];
        let colours = [random.of(&COLOURS), random.of(&COLOURS)];
        let from = random.below(frames);
        Self {
            colours: colours.map(|colour| colour.map(|sample| sample * scale)),
            hold: (!random.one_in(3)).then(|| 1 + random.below(5)),
            changes: [from, from + random.below(frames)],
            above: random.one_in(2),
        }
    }

    fn colour(&self, frame: usize) -> [u16; 3] {
        let [from, to] = self.changes;
        let changes = self
            .hold
            .map_or(0, |hold| frame.clamp(from, to).abs_diff(from) / hold);
        self.colours[changes % 2]
    }
}

/// A number below 1,000 for each sample of each frame, the same each time.
fn noise(frame: usize, at: usize) -> usize {
    let mixed = (frame * 7_919 + at).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (mixed ^ (mixed >> 29)) % 1_000
}

/// The clip of `seed` in `scenes.rs`, changed in some ways.
#[expect(
    clippy::too_many_lines,
    reason = "each change is a few lines, and they share what the clip is"
)]
pub fn clip(seed: u64, longest: usize) -> Clip {
    let mut random = Random(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let width = random.of(&[
        None,
        None,
        None,
        Some(192),
        Some(256),
        Some(320),
        Some(4_160),
    ]);
    let longest = if width == Some(4_160) {
        longest.min(LONGEST_WIDE)
    } else {
        longest
    };
    let Clip {
        mut frames,
        ranges,
        mut name,
    } = scenes::clip(seed, longest);
    let format = *frames[0].format();
    let old_width = usize::try_from(format.width).expect("a width");
    let width = width.filter(|&width| width > old_width);
    let eight = format.bit_depth.bits() == 8;
    let scale = 1 << (format.bit_depth.bits() - 8);
    let again = random.of(&[0, 0, 2, 5]);
    let greys = random.of(&[0, 0, 3, 8]);
    let outside = random.one_in(3);
    let dark = random.one_in(4).then(|| random.of(&[4, 6, 12]));
    let specks = random.one_in(4);
    let full = random.one_in(4);
    let rgb = random.one_in(4);
    let flats: Vec<Flat> = (0..random.of(&[0, 1, 2, 3, 4]))
        .map(|_| Flat::random(&mut random, scale, frames.len()))
        .collect();
    let mut colour = format.colour;
    if full {
        colour.range = Levels::Full;
    }
    if rgb {
        colour.matrix = Matrix::Identity;
    }
    let height = usize::try_from(format.height).expect("a height") + 16 * flats.len();
    let format = FrameFormat {
        width: u32::try_from(width.unwrap_or(old_width)).expect("32 bits"),
        height: u32::try_from(height).expect("32 bits"),
        colour,
        ..format
    };
    for index in 0..frames.len() {
        let timestamp = frames[index].timestamp();
        let pixels = if index > 0 && again > 0 && random.one_in(again) {
            frames[index - 1].pixels().clone()
        } else {
            let mut planes = Planes::of(&frames[index]);
            if greys > 0 && random.one_in(greys) {
                planes.cb.fill(128 * scale);
                planes.cr.fill(128 * scale);
            }
            for (at, y) in planes.y.iter_mut().enumerate() {
                if let Some(dark) = dark
                    && at % planes.width >= planes.width / 2
                {
                    *y = 16 * scale + (*y).saturating_sub(16 * scale) / dark;
                }
                if specks && noise(index / 3, at) == 0 {
                    *y += 1;
                }
                if outside && *y <= 19 * scale {
                    *y = scale * u16::try_from(noise(index, at) % 17).expect("a code value");
                }
                if outside && *y >= 230 * scale {
                    *y =
                        scale * (235 + u16::try_from(noise(index, at) % 20).expect("a code value"));
                }
            }
            if let Some(width) = width {
                planes.widen(width);
            }
            for flat in &flats {
                planes.add_flat(flat.colour(index), flat.above);
            }
            if rgb {
                Pixels::PackedRgb(planes.rgb(scale, format.bit_depth.max_code()))
            } else {
                planes.into_pixels(eight)
            }
        };
        frames[index] = Frame::new(format, timestamp, pixels).expect("a frame of the format");
    }
    name = format!(
        "varied {name}, now {} by {height}: again {again}, greys {greys}, outside {outside}, \
         dark {dark:?}, specks {specks}, full {full}, rgb {rgb}, {} flat",
        format.width,
        flats.len()
    );
    Clip {
        frames,
        ranges,
        name,
    }
}

fn format([width, height]: [usize; 2], bits: u8) -> FrameFormat {
    FrameFormat {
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
    }
}

/// One or two rectangles that flash while they cross a picture, over flat or mixed ground. They
/// go back at the edges.
pub fn moving(seed: u64, longest: usize) -> Clip {
    const PAIRS: [[Colour; 2]; 7] = [
        [[199, 128, 128], [82, 128, 128]],
        [[235, 128, 128], [16, 128, 128]],
        [[120, 128, 128], [40, 128, 128]],
        [[63, 102, 240], [131, 128, 128]],
        [[81, 90, 240], [16, 128, 128]],
        [[126, 96, 140], [61, 103, 237]],
        [[180, 110, 150], [70, 150, 120]],
    ];
    struct Rectangle {
        area: Area,
        colours: [Colour; 2],
        hold: usize,
        step: [usize; 2],
    }
    let mut random = Random(seed.wrapping_mul(0xA076_1D64_78BD_642F) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let (width, height) = random.of(&[(192, 108), (200, 96), (256, 128), (320, 180), (640, 360)]);
    let rate = random.of(&[24, 25, 30, 50, 60]);
    let (columns, rows) = (width / 2, height / 2);
    let flat = random.one_in(2);
    let ground = random.of(&[16, 40, 126, 200]);
    let blocks = (0..columns * rows)
        .map(|at| {
            let grain = if flat { 0 } else { noise(0, at) % 24 };
            [ground + u8::try_from(grain).expect("8 bits"), 128, 128]
        })
        .collect();
    let ground = Picture { columns, blocks };
    let rectangles: Vec<Rectangle> = (0..=random.below(2))
        .map(|_| {
            // From a small square to more than half of the picture.
            let part = random.of(&[1, 2, 3, 4, 5]);
            let side = |random: &mut Random, blocks: usize| {
                (blocks * part / 8 + random.below(8)).clamp(4, blocks)
            };
            let (wide, tall) = (side(&mut random, columns), side(&mut random, rows));
            Rectangle {
                area: Area {
                    left: random.below(columns - wide + 1),
                    top: random.below(rows - tall + 1),
                    width: wide,
                    height: tall,
                    sparse: random.of(&[1, 1, 1, 2]),
                },
                colours: random.of(&PAIRS),
                hold: 1 + random.below(4),
                step: [random.below(9), random.below(5)],
            }
        })
        .collect();
    let format = format([width, height], random.of(&[8, 8, 8, 10]));
    let time_base = TimeBase::new(1, rate).expect("a rate");
    let still = random.below(20);
    let length = (still + 20 + random.below(100)).min(longest);
    let frames: Vec<Frame> = (0..length)
        .map(|place| {
            let mut picture = Picture {
                columns,
                blocks: ground.blocks.clone(),
            };
            let index = place.saturating_sub(still);
            for of in &rectangles {
                let back_and_forth = |from: usize, step: usize, room: usize| {
                    let at = (from + step * index) % (2 * room).max(1);
                    at.min(2 * room - at)
                };
                let area = Area {
                    left: back_and_forth(of.area.left, of.step[0], columns - of.area.width),
                    top: back_and_forth(of.area.top, of.step[1], rows - of.area.height),
                    ..of.area
                };
                picture.change(area, |block| *block = of.colours[index / of.hold % 2]);
            }
            let pts = i64::try_from(place).expect("a short clip");
            picture.frame(format, Timestamp { pts, time_base })
        })
        .collect();
    let mut ranges = Vec::new();
    let mut from = 0;
    while from < length {
        let to = length.min(from + 1 + random.below(60));
        ranges.push(from..to);
        from = to;
    }
    Clip {
        frames,
        ranges,
        name: format!("moving {seed}: {width} by {height}, {rate} fps, {length} frames"),
    }
}

/// Still rectangles that change at almost every frame, mostly between a red and a grey, in bursts
/// with pauses between them. The pictures are 8-bit, have a colour from the start and are a
/// multiple of 64 samples wide.
///
/// They are for the batches of Ofcom alone (`plan_band_batch` in `src/analysis/batch.rs`). Such a
/// batch ends before the first frame that can fail, or with it. So a failing frame is the last of
/// a batch only when the change before it is one frame earlier, which the other clips have too
/// seldom.
pub fn quick(seed: u64, longest: usize) -> Clip {
    const PAIRS: [[Colour; 2]; 8] = [
        [[63, 102, 240], [131, 128, 128]],
        [[63, 102, 240], [131, 128, 128]],
        [[61, 103, 237], [126, 96, 140]],
        [[81, 90, 240], [16, 128, 128]],
        [[55, 105, 190], [120, 128, 128]],
        [[63, 102, 240], [200, 128, 128]],
        [[199, 128, 128], [82, 128, 128]],
        [[120, 120, 134], [40, 128, 128]],
    ];
    let mut random = Random(seed.wrapping_mul(0xE703_7ED1_A0B4_28DB) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let width = random.of(&[64, 128, 192, 256, 320]);
    let height = random.of(&[16, 24, 32, 48, 64]);
    let rate = random.of(&[8, 10, 12, 15, 20, 24, 24, 25, 25, 25]);
    let (columns, rows) = (width / 2, height / 2);
    let ground = [
        40 + u8::try_from(random.below(150)).expect("8 bits"),
        124,
        134,
    ];
    let mut picture = Picture {
        columns,
        blocks: vec![ground; columns * rows],
    };
    let format = format([width, height], 8);
    let time_base = TimeBase::new(1, u32::try_from(rate).expect("a rate")).expect("a rate");
    let mut frames = Vec::new();
    while frames.len() < longest {
        let still = 3 + random.below(2 * rate);
        let areas = [(); 2].map(|()| Area::random(&mut random, columns, rows));
        let pairs = [random.of(&PAIRS), random.of(&PAIRS)];
        let both = random.one_in(3);
        let changes = 4 + random.below(12);
        // How often a colour stays for one more frame.
        let slower = random.of(&[4, 8, 100]);
        let mut lengths = vec![still];
        lengths.extend((0..changes).map(|_| 1 + usize::from(random.one_in(slower))));
        for (change, length) in lengths.into_iter().enumerate() {
            if change > 0 {
                picture.change(areas[0], |block| *block = pairs[0][change % 2]);
                if both {
                    picture.change(areas[1], |block| *block = pairs[1][change % 2]);
                }
            }
            for _ in 0..length {
                let pts = i64::try_from(frames.len()).expect("a short clip");
                frames.push(picture.frame(format, Timestamp { pts, time_base }));
            }
        }
        if random.one_in(2) {
            picture.blocks.fill(ground);
        }
    }
    let length = frames.len();
    let from = random.below(length);
    Clip {
        frames,
        ranges: [0..from, from..length]
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect(),
        name: format!("quick {seed}: {width} by {height}, {rate} fps, {length} frames"),
    }
}

/// The luma whose luminance is about `luminance` of 200 cd/m², by BT.1886.
fn luma_of(luminance: f64) -> f64 {
    16.0 + 219.0 * libm::pow(luminance.clamp(0.0, 200.0) / 200.0, 1.0 / 2.4)
}

/// One burst of flashes just around a limit: the area around a quarter of the picture, a change
/// around the least one that counts, a darker state around the brightest one that counts, a red
/// around the least distance, the sixth to eighth change, or the seventh around one second after
/// the first. The rest of the burst is over its limit, so about half of the clips fail.
#[expect(
    clippy::too_many_lines,
    reason = "each limit is a few lines, and they share what the clip is"
)]
pub fn around_a_limit(seed: u64) -> Clip {
    // About 0.2 apart in u'v', the least distance that counts. Small changes move them over it.
    const REDS: [[Colour; 2]; 3] = [
        [[90, 127, 215], [126, 96, 140]],
        [[105, 99, 198], [81, 191, 210]],
        [[85, 144, 217], [125, 84, 140]],
    ];
    const FULL: [[Colour; 2]; 3] = [
        [[63, 102, 240], [131, 128, 128]],
        [[199, 128, 128], [82, 128, 128]],
        [[235, 128, 128], [16, 128, 128]],
    ];
    let mut random = Random(seed.wrapping_mul(0x8EBC_6AF0_9C88_C6E3) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let width = random.of(&[64, 64, 128, 128, 192, 256, 200]);
    let height = random.of(&[16, 32, 32, 48, 64]);
    let rate = random.of(&[10, 12, 15, 24, 25, 25, 30, 50, 60]);
    let (columns, rows) = (width / 2, height / 2);
    let limit = random.of(&["area", "change", "dark", "red", "number", "time"]);
    let near = |random: &mut Random, around: f64, by: usize| {
        let by_chance = f64::from(u32::try_from(random.below(2 * by + 1)).expect("small"));
        let luma = around + by_chance - f64::from(u32::try_from(by).expect("small"));
        (16..=235_u8)
            .min_by(|&a, &b| {
                let far = |luma_code: u8| (f64::from(luma_code) - luma).abs();
                far(a).total_cmp(&far(b))
            })
            .expect("a luma")
    };
    let mut colours = random.of(&FULL);
    match limit {
        "change" => {
            let dark = f64::from(u32::try_from(random.below(130)).expect("small"));
            colours = [
                [near(&mut random, luma_of(dark + 20.0), 2), 128, 128],
                [near(&mut random, luma_of(dark), 0), 128, 128],
            ];
        }
        "dark" => {
            colours = [
                [235, 128, 128],
                [near(&mut random, luma_of(160.0), 3), 128, 128],
            ];
        }
        "red" => {
            colours = random.of(&REDS);
            for sample in colours.iter_mut().flatten() {
                *sample = *sample + u8::try_from(random.below(5)).expect("8 bits") - 2;
            }
        }
        _ => {}
    }
    let blocks = columns * rows;
    let area = if limit == "area" {
        blocks / 4 + random.below(5) - 2
    } else {
        blocks / 4 + 1 + random.below(blocks * 3 / 4)
    };
    let start = random.below(blocks - area + 1);
    let changes = match limit {
        "number" => 6 + random.below(3),
        _ => 7 + random.below(4),
    };
    // The seventh change around one second after the first, or within 0.6 seconds.
    let mut lengths: Vec<usize> = if limit == "time" {
        let whole = rate - 1 + random.below(3);
        (0..changes)
            .map(|change| whole * (change % 6 + 1) / 6 - whole * (change % 6) / 6)
            .collect()
    } else {
        let hold = 1 + random.below((rate / 10).max(1));
        vec![hold; changes]
    };
    let still = 3 + random.below(rate);
    lengths.insert(0, still);
    lengths.push(random.below(rate));
    let format = format([width, height], random.of(&[8, 8, 8, 10]));
    let time_base = TimeBase::new(1, u32::try_from(rate).expect("a rate")).expect("a rate");
    let ground = [colours[1][0], 124, 134];
    let mut picture = Picture {
        columns,
        blocks: vec![if random.one_in(2) { ground } else { colours[1] }; blocks],
    };
    picture.blocks[start..start + area].fill(colours[1]);
    // Something that has a colour, outside the changes, or the analysis takes the video as grey.
    if let Some(corner) = (0..blocks).find(|at| !(start..start + area).contains(at)) {
        picture.blocks[corner] = [100, 120, 136];
    }
    let mut frames = Vec::new();
    for (change, length) in lengths.into_iter().enumerate() {
        if (1..=changes).contains(&change) {
            picture.blocks[start..start + area].fill(colours[(change + 1) % 2]);
        }
        for _ in 0..length {
            let pts = i64::try_from(frames.len()).expect("a short clip");
            frames.push(picture.frame(format, Timestamp { pts, time_base }));
        }
    }
    let length = frames.len();
    let from = random.below(length);
    Clip {
        frames,
        ranges: [0..from, from..length]
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect(),
        name: format!(
            "around a limit {seed}: {limit}, {width} by {height}, {rate} fps, {area} of {blocks} \
             blocks, {changes} changes of {colours:?}"
        ),
    }
}

/// The narrow-range Y'CbCr colour of 8-bit R'G'B', by the BT.709 matrix.
fn ycbcr_of(rgb: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(|code| f64::from(code) / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    [
        16.0 + 219.0 * y,
        128.0 + 224.0 * (b - y) / 1.8556,
        128.0 + 224.0 * (r - y) / 1.5748,
    ]
}

/// Three to six colours on both sides of the edge of the saturated reds, half the time close to the
/// four of issue 374.
fn cycle_of_colours(random: &mut Random) -> Vec<[u8; 3]> {
    // The red, magenta, red and yellow of issue 374, two pairs of which are 0.2 apart.
    const FOUR: [[u8; 3]; 4] = [[255, 0, 90], [255, 0, 248], [255, 93, 0], [143, 143, 0]];
    let code = |random: &mut Random, from: usize, to: usize| {
        u8::try_from(from + random.below(to - from + 1)).expect("8 bits")
    };
    let mut colours: Vec<[u8; 3]> = if random.one_in(2) {
        FOUR.map(|colour| colour.map(|of| of.saturating_sub(code(random, 0, 6))))
            .into()
    } else {
        (0..3 + random.below(4))
            .map(|_| match random.below(4) {
                0 | 1 => [
                    code(random, 90, 255),
                    code(random, 0, 95),
                    code(random, 0, 110),
                ],
                2 => [
                    code(random, 90, 255),
                    code(random, 0, 60),
                    code(random, 130, 255),
                ],
                _ => [
                    code(random, 60, 180),
                    code(random, 60, 180),
                    code(random, 0, 90),
                ],
            })
            .collect()
    };
    if random.one_in(2) {
        colours.reverse();
    }
    colours
}

/// Rectangles whose colour goes round a cycle of three to six colours on both sides of the edge of
/// the saturated reds, some of them less than 0.2 apart in u'v' and some more, with an occasional
/// black frame. Their red share turns more than twice a cycle, so the two readings of its turning
/// points part, in every way they can.
pub fn turning(seed: u64, longest: usize) -> Clip {
    struct Rectangle {
        area: Area,
        colours: Vec<[u8; 3]>,
        leg: usize,
        delay: usize,
    }
    let mut random = Random(seed.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) | 1);
    for _ in 0..4 {
        random.below(2);
    }
    let width = random.of(&[64, 64, 128, 192, 200]);
    let height = random.of(&[16, 24, 32, 48]);
    let rate = random.of(&[24, 25, 30, 50, 60, 60, 120]);
    let (columns, rows) = (width / 2, height / 2);
    let rectangles: Vec<Rectangle> = (0..=random.below(3))
        .map(|_| Rectangle {
            colours: cycle_of_colours(&mut random),
            area: Area::random(&mut random, columns, rows),
            leg: 1 + random.below(rate / 13 + 1),
            delay: random.below(12),
        })
        .collect();
    let black = random.of(&[0, 0, 0, 30, 90]);
    let specks = random.one_in(3);
    let format = format([width, height], random.of(&[8, 8, 8, 10]));
    let time_base = TimeBase::new(1, u32::try_from(rate).expect("a rate")).expect("a rate");
    let length = longest.min(rate * 2 + random.below(rate));
    let frames: Vec<Frame> = (0..length)
        .map(|place| {
            let ground = [100, 120, 136];
            let mut picture = Picture {
                columns,
                blocks: vec![ground; columns * rows],
            };
            for of in &rectangles {
                let at = place.saturating_sub(of.delay);
                let step = u32::try_from(at % of.leg).expect("a short leg");
                let part = f64::from(step) / f64::from(u32::try_from(of.leg).expect("a leg"));
                let turn = at / of.leg % of.colours.len();
                let ends = [turn, (turn + 1) % of.colours.len()].map(|at| ycbcr_of(of.colours[at]));
                let colour: Colour = std::array::from_fn(|i| {
                    let sample = ends[0][i] + part * (ends[1][i] - ends[0][i]);
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a sample of the narrow range"
                    )]
                    let sample = libm::round(sample) as u8;
                    sample
                });
                picture.change(of.area, |block| *block = colour);
            }
            for (at, block) in picture.blocks.iter_mut().enumerate() {
                if specks && noise(place, at) < 20 {
                    block[2] = block[2].saturating_sub(12);
                }
            }
            if black > 0 && noise(place, 0).is_multiple_of(black) {
                picture.blocks.fill([16, 128, 128]);
            }
            let pts = i64::try_from(place).expect("a short clip");
            picture.frame(format, Timestamp { pts, time_base })
        })
        .collect();
    let from = random.below(length);
    let name = format!(
        "turning {seed}: {width} by {height}, {rate} fps, {length} frames, black {black}, specks \
         {specks}, {:?}",
        rectangles
            .iter()
            .map(|of| (&of.colours, of.leg, of.delay))
            .collect::<Vec<_>>()
    );
    Clip {
        frames,
        ranges: [0..from, from..length]
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect(),
        name,
    }
}

/// A gentle flash of ten changes, one every third frame from frame 40 on, on an object that moves, and
/// a column that goes through colours from frame `turns_at` on and stays at a red. By the unbroken
/// reading of the red share, its newest red transition starts at the last yellow, in frame
/// `turns_at + 23`. The other readings have none after frame `turns_at + 16`, as the share turns back
/// before it gets there. The object moves over column 80 and never reaches column 304. The clip has 25
/// frames a second, because six rule sets are analysed in batches only up to 26.
pub fn gentle_over_a_turning_red(turns_at: usize, column: usize) -> Clip {
    const COLOURS: [[u8; 3]; 8] = [
        [143, 143, 0],
        [255, 0, 90],
        [255, 0, 90],
        [255, 0, 248],
        [255, 93, 0],
        [143, 143, 0],
        [255, 101, 52],
        [255, 58, 20],
    ];
    const COLUMNS: usize = 320;
    const FIRST_CHANGE: usize = 40;
    let format = format([2 * COLUMNS, 32], 8);
    let time_base = TimeBase::new(1, 25).expect("a rate");
    let [dark, bright]: [Colour; 2] = [[109, 128, 128], [138, 128, 128]];
    let frames: Vec<Frame> = (0..90)
        .map(|place: usize| {
            let since = place.saturating_sub(FIRST_CHANGE);
            let left = since * 6;
            let lit = place >= FIRST_CHANGE && since < 30 && (since / 3).is_multiple_of(2);
            let mut row = vec![dark; COLUMNS];
            if lit {
                row[left..left + 96].fill(bright);
            }
            let step = place.saturating_sub(turns_at) / 4;
            row[column] = ycbcr_of(COLOURS[step.min(COLOURS.len() - 1)]).map(|sample| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a sample of the narrow range"
                )]
                let sample = libm::round(sample) as u8;
                sample
            });
            let picture = Picture {
                columns: COLUMNS,
                blocks: row.repeat(16),
            };
            let pts = i64::try_from(place).expect("a short clip");
            picture.frame(format, Timestamp { pts, time_base })
        })
        .collect();
    let ranges = vec![0..30, 30..60, 60..frames.len()];
    Clip {
        frames,
        ranges,
        name: format!("a red in column {column} that turns from frame {turns_at} on"),
    }
}
