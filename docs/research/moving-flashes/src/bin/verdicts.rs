//! What seizurecheck itself says on the scenes, Trace's videos or files. A line holds a name and one entry for each of
//! WCAG, Trace, ISO, ITU-R, Ofcom and NHK/JBA: `p` for a pass, `F` for a failure of the count per pixel or for red,
//! and `m` with the largest area for a failure that only the count over the whole frame gives. The spans of that
//! count follow after the bar.
//!
//! `verdicts scenes|trace|sweep <part> <of how many parts> [part of a name]` or `verdicts file <path>...`.
#[path = "../scenes.rs"]
#[allow(dead_code)]
mod scenes;
use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions, Limit};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use seizurecheck_core::rule_set::RULE_SETS;
use seizurecheck_core::viewing_condition::ViewingCondition;

struct Run {
    name: String,
    analyzer: Option<Analyzer>,
}
impl Run {
    fn push(&mut self, f: &Frame) {
        let a = self.analyzer.get_or_insert_with(|| {
            let sets: Vec<_> = RULE_SETS
                .iter()
                .map(|r| {
                    let mut r = *r;
                    r.pattern = None;
                    r
                })
                .collect();
            let threads = std::env::var("LAB_THREADS").ok().and_then(|t| t.parse().ok()).unwrap_or(2);
            let options = AnalyzerOptions {
                threads: std::num::NonZeroUsize::new(threads).unwrap(),
                ..Default::default()
            };
            Analyzer::with_options(&sets, ViewingCondition::Default, *f.format(), options).unwrap()
        });
        a.push(f).unwrap();
    }
    fn say(self) {
        let Some(a) = self.analyzer else { return };
        let mut line = String::new();
        let mut spans = String::new();
        for r in a.finish().unwrap().results {
            let share = |f: &seizurecheck_core::analysis::Failure| 100.0 * f.area_pixels as f64 / f.region_pixels as f64;
            let moving: Vec<_> = r.failures.iter().filter(|f| f.limit == Limit::MovingFlashes).collect();
            let best = moving.iter().map(|f| share(f)).fold(0.0, f64::max);
            line += &if r.failures.is_empty() {
                "     p".into()
            } else if moving.len() < r.failures.len() {
                "     F".into()
            } else {
                format!(" m{best:4.1}")
            };
            for f in moving {
                let s = |t: Timestamp| t.pts as f64 * f64::from(t.time_base.numerator()) / f64::from(t.time_base.denominator());
                spans += &format!(" {}:{:.2}-{:.2}:{:.1}%", r.rule_set.id.as_str(), s(f.start.timestamp), s(f.end.timestamp), share(f));
            }
        }
        println!("{:<62}{line} |{spans}", self.name);
    }
}

fn rgb(w: usize, h: usize, pts: i64, rate: (u32, u32), px: Vec<u16>) -> Frame {
    let colour = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::Srgb,
        matrix: Matrix::Identity,
        range: Range::Full,
    };
    let format = FrameFormat {
        width: w as u32,
        height: h as u32,
        bit_depth: BitDepth::new(8).unwrap(),
        colour,
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(rate.1, rate.0).unwrap();
    Frame::new(format, Timestamp { pts, time_base }, Pixels::PackedRgb(px)).unwrap()
}

/// Numbers by chance that are the same on every run.
struct Chance(u64);
impl Chance {
    fn from_to(&mut self, from: i64, to: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        from + (self.0 % (to - from) as u64) as i64
    }
}

/// White and black bars, or bars of `light` and black, that repeat and slide.
#[derive(Clone)]
struct Pan {
    bars: Vec<i64>,
    step: i64,
    light: u8,
}
impl Pan {
    fn at(&self, f: i64, x: i64) -> u8 {
        let mut left = (x + self.step * f).rem_euclid(self.bars.iter().sum());
        for (i, bar) in self.bars.iter().enumerate() {
            if left < *bar {
                return if i % 2 == 0 { self.light } else { 0 };
            }
            left -= bar;
        }
        unreachable!()
    }
}

/// Generated pictures of 480 by 270 pixels, 45 frames at 30 frames a second: steady pans over bars, steady objects,
/// and objects that flash 7.5 times a second over a pan, with the same object flashing over black and steady over the
/// pan. `tally.py --sweep` counts them.
fn sweep(part: usize, of: usize, filter: &str) {
    const W: i64 = 480;
    const H: i64 = 270;
    let mut number = 0;
    let mut say = |name: String, at: &dyn Fn(i64, i64, i64) -> u8| {
        number += 1;
        if number % of != part || !name.contains(filter) {
            return;
        }
        let mut run = Run { name, analyzer: None };
        for f in 0..45 {
            let grey = (0..W * H).flat_map(|i| [u16::from(at(f, i % W, i / W)); 3]).collect();
            run.push(&rgb(W as usize, H as usize, f, (30, 1), grey));
        }
        run.say();
    };
    let mut chance = Chance(88_172_645_463_325_252);
    for _ in 0..12_000 {
        let count = if chance.from_to(0, 2) == 1 { 4 } else { 2 };
        let bars: Vec<i64> = (0..count).map(|_| chance.from_to(40, 476)).collect();
        let step = chance.from_to(6, 90);
        let flashes = (step * 30 * count / 2) as f64 / bars.iter().sum::<i64>() as f64;
        if flashes <= 4.0 {
            let pan = Pan { bars, step, light: 255 };
            say(format!("pan {:?} step {step} {flashes:.2}/s", pan.bars), &|f, x, _| pan.at(f, x));
        }
    }
    for (w, h) in [(72, H), (100, H), (144, H), (200, H), (260, H), (200, 200), (120, 160)] {
        for down in [0, 7, 40] {
            for step in (8..=120).step_by(4) {
                say(format!("steady {w}x{h} step {step},{down}"), &|f, x, y| {
                    let inside = (x - step * f).rem_euclid(W + w) < w && (y - down * f).rem_euclid(H + h) < h;
                    if inside { 255 } else { 0 }
                });
            }
        }
    }
    for n in 0..1_500 {
        let bars = vec![chance.from_to(60, 300), chance.from_to(60, 300)];
        let pan = Pan { bars, step: chance.from_to(-48, 49), light: 188 };
        let (w, h) = (chance.from_to(60, 200), chance.from_to(60, 271));
        let (left, top) = (chance.from_to(0, W - w), chance.from_to(0, H - h + 1));
        let step = chance.from_to(-24, 25);
        let inside = |f: i64, x: i64, y: i64| {
            (left + step * f..left + step * f + w).contains(&x) && (top..top + h).contains(&y)
        };
        let flash = |f: i64| if f / 2 % 2 == 0 { 255 } else { 0 };
        let flashes = (pan.step.abs() * 30) as f64 / pan.bars.iter().sum::<i64>() as f64;
        let of = format!("{n} {w}x{h} step {step} pan {:?} {} {flashes:.2}/s", pan.bars, pan.step);
        say(format!("flash over black {of}"), &|f, x, y| if inside(f, x, y) { flash(f) } else { 0 });
        say(format!("flash over pan {of}"), &|f, x, y| if inside(f, x, y) { flash(f) } else { pan.at(f, x) });
        say(format!("lit over pan {of}"), &|f, x, y| if inside(f, x, y) { 255 } else { pan.at(f, x) });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "file" {
        for path in &args[1..] {
            let mut run = Run { name: path.rsplit('/').next().unwrap().into(), analyzer: None };
            for f in seizurecheck_decode::VideoFile::open(path).unwrap() {
                match f {
                    Ok(f) => run.push(&f),
                    Err(e) => {
                        eprintln!("{path}: {e}");
                        break;
                    }
                }
            }
            run.say();
        }
        return;
    }
    let (part, of): (usize, usize) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let filter = args.get(3).cloned().unwrap_or_default();
    if args[0] == "sweep" {
        sweep(part, of, &filter);
    } else if args[0] == "scenes" {
        for (_, s) in scenes::all().iter().enumerate().filter(|(i, s)| i % of == part && s.name.contains(&filter)) {
            let mut run = Run { name: s.name.clone(), analyzer: None };
            for f in 0..s.frames {
                let mut px = Vec::with_capacity(s.w * s.h * 3);
                for y in 0..s.h {
                    for x in 0..s.w {
                        px.extend((s.at)(f, x, y).map(u16::from));
                    }
                }
                run.push(&rgb(s.w, s.h, f as i64, (30, 1), px));
            }
            run.say();
        }
    } else {
        let media = seizurecheck_testgen::TraceMedia::vendored().unwrap();
        for (_, test) in media.tests().enumerate().filter(|(i, t)| i % of == part && t.name().contains(&filter)) {
            let d = media.definition(test).unwrap();
            let mut run = Run { name: format!("{}/{}", test.set(), test.name()), analyzer: None };
            for f in d.frames().unwrap() {
                let px: Vec<u16> = match f.samples {
                    seizurecheck_testgen::Samples::Eight(s) => s.into_iter().map(u16::from).collect(),
                    seizurecheck_testgen::Samples::Sixteen(s) => s,
                };
                let rate = (f.time_base.denominator, f.time_base.numerator);
                run.push(&rgb(f.width as usize, f.height as usize, f.timestamp, rate, px));
            }
            run.say();
        }
    }
}
