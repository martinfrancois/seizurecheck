//! Research prototype, not for merge: clears a luminance flash failure that fine scrolling
//! content alone made. It runs after the analysis, on the frames around a failure, and can only
//! remove a whole failure. It never adds one and never shortens one.
//!
//! `SEIZURECHECK_MOTION_REVIEW` switches it on; the value 2 also prints a line per failure.
//!
//! A failure is cleared when all three conditions hold at every frame:
//! 1. the picture averaged over a box of 24 pixels of a 1920-wide frame breaks no luminance flash
//!    limit of any rule set, and
//! 2. at least 9 of 10 of the transitions at the failing pixels lie in tiles whose change a
//!    motion explains, forward and backward, along which the picture does not repeat within a
//!    third of a second, and whose picture was not in place before within the second. What is
//!    left over in any second must fit in a quarter of WCAG's field, and
//! 3. the count whose state is carried along the motion breaks no luminance flash limit either.
#![allow(missing_docs, clippy::pedantic, clippy::nursery, clippy::restriction)]

use crate::analysis::{Analysis, Limit, Verdict};
use crate::frame::Frame;
use crate::photometry::{PhotometricModel, Photometer};
use crate::rule_set::FlashKind;
use crate::viewing_condition::ViewingCondition;

const BOX: f64 = 24.0;
const TILE: f64 = 48.0;
const FIELD: f64 = 144.0;
const REACH: f64 = 0.05;
const TOLERANCE: f32 = 16.0;
const REPEATS: f32 = 0.7;
const GOOD: f64 = 0.9;
const MARGIN: usize = 4;
const THREADS: usize = 5;

/// Whether the research switch is on.
#[must_use]
pub fn enabled() -> bool {
    std::env::var_os("SEIZURECHECK_MOTION_REVIEW").is_some()
}

fn verbose() -> bool {
    std::env::var("SEIZURECHECK_MOTION_REVIEW").is_ok_and(|v| v == "2")
}

/// Only measures each failure for a note under it, and clears nothing.
fn note_only() -> bool {
    std::env::var("SEIZURECHECK_MOTION_REVIEW").is_ok_and(|v| v == "3")
}

/// Form C of the eighth attempt: the count along the motion takes every change.
fn form_c() -> bool {
    std::env::var("SEIZURECHECK_MOTION_FORM").is_ok_and(|v| v == "C")
}

/// One frame as the review reads it: luminance in 1/256 cd/m2.
#[derive(Debug)]
pub struct Picture {
    seconds: f64,
    position: u64,
    light: Vec<u16>,
}

#[derive(Debug)]
pub struct Pictures {
    width: usize,
    height: usize,
    model: PhotometricModel,
    photometer: Photometer,
    list: Vec<Picture>,
}

impl Pictures {
    /// `None` for content the prototype never clears: HDR and stated display gammas.
    #[must_use]
    pub fn new(frame: &Frame) -> Option<Self> {
        let format = frame.format();
        let model = PhotometricModel::for_content(
            format.colour.transfer,
            crate::photometry::SdrVideoDisplay::Bt1886,
        );
        matches!(model, PhotometricModel::Srgb | PhotometricModel::Bt1886).then(|| Self {
            width: frame.width(),
            height: frame.height(),
            model,
            photometer: Photometer::new(
                model,
                format.bit_depth,
                format.colour.range,
                format.colour.primaries,
            ),
            list: Vec::new(),
        })
    }

    pub fn push(&mut self, position: u64, frame: &Frame) {
        let at = frame.timestamp();
        let mut light = Vec::with_capacity(self.width * self.height);
        let mut row = Vec::new();
        for index in 0..self.height {
            crate::conversion::rgb_row(frame, index, &mut row);
            light.extend(
                row.iter()
                    .map(|&rgb| (self.photometer.luminance(rgb) >> 8).min(65_535) as u16),
            );
        }
        self.list.push(Picture {
            seconds: at.pts as f64 * f64::from(at.time_base.numerator())
                / f64::from(at.time_base.denominator()),
            position,
            light,
        });
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }
}

/// The frames a review of `analysis` reads: from a second and two frames before each luminance
/// flash failure to its end, joined where they overlap.
#[must_use]
pub fn windows(analysis: &Analysis) -> Vec<(u64, u64)> {
    let rate = |f: &crate::analysis::Failure| {
        let t = f.start.timestamp;
        let s = t.pts as f64 * f64::from(t.time_base.numerator()) / f64::from(t.time_base.denominator());
        if s > 0.0 { f.start.frame as f64 / s } else { 60.0 }
    };
    let mut all: Vec<(u64, u64)> = analysis
        .results
        .iter()
        .flat_map(|r| &r.failures)
        .filter(|f| reviewed(f.kind, f.limit))
        // Two seconds and a bit, so that the counts of the second before the failure are whole.
        .map(|f| (f.start.frame.saturating_sub((rate(f) * 2.2) as u64 + 4), f.end.frame))
        .collect();
    all.sort_unstable();
    let mut joined: Vec<(u64, u64)> = Vec::new();
    for (a, b) in all {
        match joined.last_mut() {
            Some(last) if a <= last.1 + 1 => last.1 = last.1.max(b),
            _ => joined.push((a, b)),
        }
    }
    joined
}

fn reviewed(kind: FlashKind, limit: Limit) -> bool {
    kind == FlashKind::Luminance
        && matches!(
            limit,
            Limit::Flashes
                | Limit::RelaxedFlashes
                | Limit::RelaxedStrength
                | Limit::RelaxedDuration { .. }
        )
}

/// Reviews every luminance flash failure that lies wholly inside `pictures`.
pub fn review(analysis: &mut Analysis, pictures: &Pictures) {
    if analysis.viewing_condition != ViewingCondition::Default || pictures.list.len() < 3 {
        return;
    }
    let (first, last) = (pictures.list[0].position, pictures.list[pictures.list.len() - 1].position);
    let wanted = analysis.results.iter().flat_map(|r| &r.failures).any(|f| {
        reviewed(f.kind, f.limit) && f.start.frame >= first && f.end.frame <= last
    });
    if !wanted {
        return;
    }
    let mut judge = Judge::new(pictures);
    for result in &mut analysis.results {
        let id = format!("{:?}", result.rule_set.id);
        result.failures.retain(|f| {
            if !reviewed(f.kind, f.limit) || f.start.frame < first || f.end.frame > last {
                return true;
            }
            let (a, b) = ((f.start.frame - first) as usize, (f.end.frame - first) as usize);
            if note_only() {
                eprintln!("note {id} {:?} {:.2}-{:.2} s area {:.1}% {}", f.limit, pictures.list[a].seconds,
                    pictures.list[b].seconds, 100.0 * f.area_pixels as f64 / f.region_pixels.max(1) as f64, judge.note(a, b));
                return true;
            }
            let (cleared, why) = judge.cleared(a, b);
            if verbose() {
                eprintln!(
                    "review {id} frames {}-{} ({:.2}-{:.2} s): {} {why}",
                    f.start.frame, f.end.frame, pictures.list[a].seconds, pictures.list[b].seconds,
                    if cleared { "CLEARED" } else { "kept" }
                );
            }
            !cleared
        });
        if result.failures.is_empty() && result.pattern.as_ref().is_none_or(|p| p.failures.is_empty()) {
            result.verdict = Verdict::Pass;
            result.verdict_under_lenient_readings = Verdict::Pass;
        }
    }
}

/// The two per-pixel counts of the luminance flash rules on one signal.
struct Count {
    before: Vec<f32>,
    before2: Vec<f32>,
    before3: Vec<f32>,
    before4: Vec<f32>,
    times: [f64; 4],
    act: Vec<f32>,
    oth: Vec<f32>,
    dir: Vec<i8>,
    runs: [Runs; 3],
    seen: usize,
}

struct Runs {
    dir: Vec<i8>,
    last: Vec<f64>,
    ring: Vec<[f64; 7]>,
}

impl Runs {
    fn new(n: usize) -> Self {
        Self { dir: vec![0; n], last: vec![-1e9; n], ring: vec![[-1e9; 7]; n] }
    }
    fn push(&mut self, i: usize, d: i8, now: f64) {
        if !(d == self.dir[i] && self.last[i] > now - SECOND) {
            self.ring[i].rotate_right(1);
            self.ring[i][0] = now;
        }
        self.dir[i] = d;
        self.last[i] = now;
    }
    fn over(&self, i: usize, now: f64) -> bool {
        self.ring[i][6] > now - SECOND
    }
}

const SECOND: f64 = 1.0 - 1e-7;

struct Marks {
    changed: Vec<bool>,
    /// Over the limit in the whole count, turning points or lookback.
    over: Vec<bool>,
    /// Over the limit counting only transitions the Trace proposal's gate admits.
    gated: bool,
}

impl Marks {
    /// Whether the count is within the area limit of every rule set.
    fn within(&self, w: usize, h: usize, k: f64) -> bool {
        let (fw, fh) = (341.0 * k, 256.0 * k);
        let (ww, wh) = ((fw.ceil() as usize).min(w), (fh.ceil() as usize).min(h));
        let area = self.over.iter().filter(|&&o| o).count();
        !self.gated && 4 * area <= self.over.len()
            && (area == 0 || f64::from(Sums::new(&self.over, w, h).most(w, h, ww, wh)) * 4.0 <= fw * fh)
    }
}

fn carry<T: Copy>(v: &mut Vec<T>, from: &[u32]) {
    if !v.is_empty() { *v = from.iter().map(|&i| v[i as usize]).collect() }
}

impl Count {
    /// Moves everything the count remembers of a pixel to where its picture went.
    fn carry(&mut self, from: &[u32]) {
        for v in [&mut self.before, &mut self.before2, &mut self.before3, &mut self.before4, &mut self.act, &mut self.oth] { carry(v, from) }
        carry(&mut self.dir, from);
        for r in &mut self.runs {
            carry(&mut r.dir, from);
            carry(&mut r.last, from);
            carry(&mut r.ring, from);
        }
    }

    fn new(n: usize) -> Self {
        Self {
            before: Vec::new(), before2: Vec::new(), before3: Vec::new(), before4: Vec::new(),
            times: [-1e9; 4],
            act: Vec::new(), oth: Vec::new(), dir: vec![0; n],
            runs: [Runs::new(n), Runs::new(n), Runs::new(n)], seen: 0,
        }
    }

    fn step(&mut self, now: f64, v: Vec<f32>, w: usize, h: usize, k: f64, balanced: Option<&[bool]>) -> Marks {
        let mut turn = vec![0i8; v.len()];
        let n = v.len();
        let mut marks = Marks { changed: vec![false; n], over: vec![false; n], gated: false };
        let mut look = vec![0i8; n];
        if self.seen == 0 {
            self.act.clone_from(&v);
            self.oth.clone_from(&v);
        } else {
            // The frames at most 66 ms old and the one before them, newest first.
            let within = self.times.iter().take_while(|&&t| now - t <= 0.066 + 1e-9).count();
            let depth = (within + 1).min(self.seen).min(4);
            for i in 0..n {
                let x = v[i];
                if x == self.before[i] {
                    // no change at this frame
                } else {
                    let (a, o) = (self.act[i], self.oth[i]);
                    let t: i8 = match self.dir[i] {
                        0 => {
                            let (hi, lo) = (a.max(x), o.min(x));
                            self.act[i] = hi;
                            self.oth[i] = lo;
                            if x - lo >= 20.0 && lo < 160.0 { self.act[i] = x; self.oth[i] = lo; 1 }
                            else if hi - x >= 20.0 && x < 160.0 { self.act[i] = x; self.oth[i] = hi; -1 }
                            else { 0 }
                        }
                        1 if x > a => { self.act[i] = x; 1 }
                        1 if a - x >= 20.0 && x < 160.0 => { self.oth[i] = a; self.act[i] = x; -1 }
                        -1 if x < a => { self.act[i] = x; -1 }
                        -1 if x - a >= 20.0 && a < 160.0 => { self.oth[i] = a; self.act[i] = x; 1 }
                        _ => 0,
                    };
                    if t != 0 {
                        self.dir[i] = t;
                        turn[i] = t;
                    }
                    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                    for j in 0..depth {
                        let u = match j { 0 => self.before[i], 1 => self.before2[i], 2 => self.before3[i], _ => self.before4[i] };
                        if u > x { if lo < f32::INFINITY { break } hi = hi.max(u) }
                        else if u < x { if hi > f32::NEG_INFINITY { break } lo = lo.min(u) }
                    }
                    let l = if lo < f32::INFINITY && x - lo >= 20.0 && lo < 160.0 { 1 }
                        else if hi > f32::NEG_INFINITY && hi - x >= 20.0 && x < 160.0 { -1 } else { 0 };
                    if l != 0 {
                        look[i] = l;
                    }
                }
            }
        }
        if let Some(balanced) = balanced {
            let m = (3.41 * k).ceil() as usize;
            for set in [&mut turn, &mut look] {
                let solid = solid(set, w, h, m);
                for i in 0..n { if balanced[i] && !solid[i] { set[i] = 0 } }
            }
        }
        for i in 0..n {
            if turn[i] != 0 { self.runs[0].push(i, turn[i], now) }
            if look[i] != 0 { self.runs[1].push(i, look[i], now) }
            marks.changed[i] = turn[i] != 0 || look[i] != 0;
        }
        let (fw, fh) = (416.0 * k, 416.0 * k);
        for d in [1i8, -1] {
            let set: Vec<bool> = look.iter().map(|&l| l == d).collect();
            let (ww, wh) = ((fw.ceil() as usize).min(w), (fh.ceil() as usize).min(h));
            if set.iter().filter(|&&s| s).count() as f64 * 4.0 < fw * fh { continue }
            let sums = Sums::new(&set, w, h);
            let hot: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)))
                .map(|(x, y)| x + ww <= w && y + wh <= h && f64::from(sums.at(x, y, ww, wh)) * 4.0 >= fw * fh)
                .collect();
            let hot = Sums::new(&hot, w, h);
            for i in 0..n {
                if set[i] {
                    let (x, y) = (i % w, i / w);
                    let (x0, y0) = ((x + 1).saturating_sub(ww), (y + 1).saturating_sub(wh));
                    if hot.at(x0, y0, x + 1 - x0, y + 1 - y0) > 0 { self.runs[2].push(i, d, now) }
                }
            }
        }
        for i in 0..n {
            marks.over[i] = self.runs[0].over(i, now) || self.runs[1].over(i, now);
            marks.gated |= self.runs[2].over(i, now);
        }
        self.before4 = core::mem::take(&mut self.before3);
        self.before3 = core::mem::take(&mut self.before2);
        self.before2 = core::mem::replace(&mut self.before, v);
        self.times.rotate_right(1);
        self.times[0] = now;
        self.seen += 1;
        marks
    }
}

/// Whether some `m` by `m` block that holds the pixel changes in the pixel's direction in every pixel.
fn solid(set: &[i8], w: usize, h: usize, m: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    if m > w || m > h { return out }
    for d in [1i8, -1] {
        let sums = Sums::new(&set.iter().map(|&s| s == d).collect::<Vec<_>>(), w, h);
        for y in 0..=h - m { for x in 0..=w - m {
            if sums.at(x, y, m, m) as usize == m * m {
                for j in y..y + m { out[j * w + x..j * w + x + m].fill(true) }
            }
        } }
    }
    out
}

/// Whether the code values around each pixel only moved: their changes add up to under a quarter of
/// their size in the box of twice WCAG's 0.1 degree.
fn balanced(now: &[u8], was: &[u8], from: Option<&[u32]>, w: usize, h: usize, k: f64) -> Vec<bool> {
    let b = ((6.82 * k).floor() as usize).max(2);
    let mut net = vec![0i64; (w + 1) * (h + 1)];
    let mut all = net.clone();
    for y in 0..h {
        let (mut a, mut c) = (0i64, 0i64);
        for x in 0..w {
            let z = y * w + x;
            let d = i64::from(now[z]) - i64::from(was[from.map_or(z, |f| f[z] as usize)]);
            a += d;
            c += d.abs();
            net[(y + 1) * (w + 1) + x + 1] = net[y * (w + 1) + x + 1] + a;
            all[(y + 1) * (w + 1) + x + 1] = all[y * (w + 1) + x + 1] + c;
        }
    }
    (0..w * h).map(|z| {
        let (x, y) = (z % w, z / w);
        let (x0, y0) = (x.saturating_sub(b / 2), y.saturating_sub(b / 2));
        let (x1, y1) = ((x + b - b / 2).min(w), (y + b - b / 2).min(h));
        let at = |s: &[i64]| s[y1 * (w + 1) + x1] + s[y0 * (w + 1) + x0] - s[y0 * (w + 1) + x1] - s[y1 * (w + 1) + x0];
        4 * at(&net).abs() < at(&all)
    }).collect()
}

struct Sums { w: usize, s: Vec<u32> }
impl Sums {
    fn new(set: &[bool], w: usize, h: usize) -> Self {
        let mut s = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += u32::from(set[y * w + x]);
                s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
            }
        }
        Self { w: w + 1, s }
    }
    fn at(&self, x: usize, y: usize, w: usize, h: usize) -> u32 {
        self.s[(y + h) * self.w + x + w] + self.s[y * self.w + x]
            - self.s[y * self.w + x + w] - self.s[(y + h) * self.w + x]
    }
    fn most(&self, w: usize, h: usize, fw: usize, fh: usize) -> u32 {
        (0..=h - fh).flat_map(|y| (0..=w - fw).map(move |x| (x, y))).map(|(x, y)| self.at(x, y, fw, fh)).max().unwrap_or(0)
    }
}

struct Judge<'a> {
    p: &'a Pictures,
    k: f64,
    curve: Vec<f32>,
    codes: Vec<Vec<u8>>,
    changed: Vec<Vec<u8>>,
    over: Vec<Vec<u8>>,
    clean: Vec<bool>,
    motions: Vec<Option<Vec<(f32, f32)>>>,
    threads: usize,
    /// Whether each tile repeats or comes back at each frame: 0 not judged, 1 no, 2 yes.
    known: Vec<std::sync::atomic::AtomicU8>,
    /// The light on Ofcom's curve for each light on the BT.1886 curve, for SDR video.
    table: Option<Vec<f32>>,
    /// Whether the count that follows the motion is within every limit, frame by frame.
    along: Option<Vec<bool>>,
}

fn pack(set: &[bool]) -> Vec<u8> {
    set.chunks(8).map(|c| c.iter().enumerate().fold(0, |b, (i, &s)| b | (u8::from(s) << i))).collect()
}
fn get(set: &[u8], i: usize) -> bool { set[i / 8] >> (i % 8) & 1 == 1 }

/// The mean of the `b` by `b` box around each pixel, mirrored at the edges.
fn coarse(v: &[f32], w: usize, h: usize, b: usize) -> Vec<f32> {
    let mirror = |i: isize, n: usize| -> usize {
        let n = n as isize;
        if n == 1 { return 0 }
        let mut i = i;
        loop { if i < 0 { i = -i } else if i >= n { i = 2 * n - 2 - i } else { return i as usize } }
    };
    let before = (b / 2) as isize;
    let mut across = vec![0f32; w * h];
    for y in 0..h {
        let row = &v[y * w..(y + 1) * w];
        let mut sum: f64 = (0..b as isize).map(|j| f64::from(row[mirror(j - before, w)])).sum();
        for x in 0..w {
            across[y * w + x] = (sum / b as f64) as f32;
            sum += f64::from(row[mirror(x as isize + b as isize - before, w)]) - f64::from(row[mirror(x as isize - before, w)]);
        }
    }
    let mut out = vec![0f32; w * h];
    let mut sums = vec![0f64; w];
    for j in 0..b as isize {
        let y = mirror(j - before, h);
        for x in 0..w { sums[x] += f64::from(across[y * w + x]) }
    }
    for y in 0..h {
        for x in 0..w { out[y * w + x] = (sums[x] / b as f64) as f32 }
        let (add, drop) = (mirror(y as isize + b as isize - before, h), mirror(y as isize - before, h));
        for x in 0..w { sums[x] += f64::from(across[add * w + x]) - f64::from(across[drop * w + x]) }
    }
    out
}

impl<'a> Judge<'a> {
    fn new(p: &'a Pictures) -> Self {
        let k = (p.width as f64 / 1920.0).max(p.height as f64 / 1080.0);
        // The light of a grey of each 8-bit level, to go from light to a level the eye sees as even.
        let curve: Vec<f32> = (0..256).map(|c| {
            let v = c as f32 / 255.0;
            200.0 * match p.model {
                PhotometricModel::Srgb => if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) },
                _ => v.powf(2.4),
            }
        }).collect();
        let mut levels = vec![0u8; 65_536];
        let mut c = 0;
        for (l, level) in levels.iter_mut().enumerate() {
            let x = l as f32 / 256.0;
            while c < 255 && (curve[c] + curve[c + 1]) / 2.0 <= x { c += 1 }
            *level = c as u8;
        }
        let ofcom = |l: f32| {
            let v = match p.model {
                PhotometricModel::Bt1886 => (l / 200.0).powf(1.0 / 2.4),
                _ => return l,
            };
            200.0 * ((700.0 * v + 19.0) / 719.0).powf(2.2)
        };
        let table: Vec<f32> = (0..65_536).map(|l| ofcom(l as f32 / 256.0)).collect();
        let (w, h) = (p.width, p.height);
        let n = w * h;
        let b = ((BOX * k).round() as usize).max(1);
        let video = p.model == PhotometricModel::Bt1886;
        let threads = std::thread::available_parallelism().map_or(1, usize::from).min(THREADS);
        // Four independent counts: the picture and the coarse picture, on either display curve.
        let run = |of: bool, rough: bool| -> Vec<(Option<(Vec<u8>, Vec<u8>)>, bool)> {
            let mut count = Count::new(n);
            p.list.iter().map(|q| {
                let light: Vec<f32> = q.light.iter().map(|&l| if of { table[usize::from(l)] } else { f32::from(l) / 256.0 }).collect();
                let light = if rough && b > 1 { coarse(&light, w, h, b) } else { light };
                let m = count.step(q.seconds, light, w, h, k, None);
                if rough {
                    (None, m.within(w, h, k))
                } else { (Some((pack(&m.changed), pack(&m.over))), true) }
            }).collect()
        };
        let (fine, rough, fine_of, rough_of) = std::thread::scope(|s| {
            let a = s.spawn(|| run(false, false));
            let b = s.spawn(|| run(false, true));
            let c = video.then(|| s.spawn(|| run(true, false)));
            let d = video.then(|| s.spawn(|| run(true, true)));
            (a.join().unwrap(), b.join().unwrap(), c.map(|c| c.join().unwrap()), d.map(|d| d.join().unwrap()))
        });
        let both = |i: usize, which: fn(&(Vec<u8>, Vec<u8>)) -> &Vec<u8>| -> Vec<u8> {
            let mut one = which(fine[i].0.as_ref().unwrap()).clone();
            if let Some(other) = &fine_of {
                for (a, b) in one.iter_mut().zip(which(other[i].0.as_ref().unwrap())) { *a |= b }
            }
            one
        };
        let m = p.list.len();
        Self {
            p, k, curve,
            codes: p.list.iter().map(|q| q.light.iter().map(|&l| levels[usize::from(l)]).collect()).collect(),
            changed: (0..m).map(|i| both(i, |x| &x.0)).collect(),
            over: (0..m).map(|i| both(i, |x| &x.1)).collect(),
            clean: (0..m).map(|i| rough[i].1 && rough_of.as_ref().is_none_or(|r| r[i].1)).collect(),
            motions: vec![None; m],
            threads,
            along: None,
            table: video.then_some(table),
            known: {
                let tile = ((TILE * k).round() as usize).max(8);
                (0..m * w.div_ceil(tile) * h.div_ceil(tile)).map(|_| 0.into()).collect()
            },
        }
    }

    fn cleared(&mut self, a: usize, b: usize) -> (bool, String) {
        let _ = &self.curve;
        if let Some(i) = (a..=b).find(|&i| !self.clean[i]) {
            return (false, format!("coarse picture fails at frame {}", self.p.list[i].position));
        }
        let (w, h) = (self.p.width, self.p.height);
        let mut over = vec![0u8; self.over[0].len()];
        for i in a..=b { for (o, x) in over.iter_mut().zip(&self.over[i]) { *o |= x } }
        let from = (0..=a).find(|&i| self.p.list[i].seconds > self.p.list[a].seconds - SECOND).unwrap_or(a).max(1);
        // What the motion leaves unexplained, frame by frame.
        let mut left: Vec<Vec<u8>> = vec![Vec::new(); b + 1];
        let tile = ((TILE * self.k).round() as usize).max(8);
        let (nx, ny) = (w.div_ceil(tile), h.div_ceil(tile));
        let (mut worst, mut judged) = (1.0f64, 0);
        // Frames far apart first: one bad frame is enough to keep the failure.
        let mut order: Vec<usize> = (from..=b).collect();
        order.sort_by_key(|&q| (q * 37) % 101);
        for q in order {
            let hit: Vec<u32> = (0..ny * nx).map(|t| {
                let (j, i) = (t / nx, t % nx);
                let mut c = 0;
                for y in j * tile..((j + 1) * tile).min(h) { for x in i * tile..((i + 1) * tile).min(w) {
                    let z = y * w + x;
                    c += u32::from(get(&self.changed[q], z) && get(&over, z));
                } }
                c
            }).collect();
            let all: u64 = hit.iter().map(|&c| u64::from(c)).sum();
            if all == 0 { continue }
            judged += 1;
            if self.motions[q].is_none() { self.motions[q] = Some(self.motion(q, tile, nx, ny)) }
            let moves = self.motions[q].as_ref().unwrap();
            let next = std::sync::atomic::AtomicUsize::new(0);
            let good: Vec<usize> = std::thread::scope(|s| {
                let hands: Vec<_> = (0..self.threads).map(|_| s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if t >= nx * ny { return out }
                        if hit[t] > 0 && self.moves(q, t / nx, t % nx, tile, moves[t], &over) { out.push(t) }
                    }
                })).collect();
                hands.into_iter().flat_map(|x| x.join().unwrap()).collect()
            });
            let mut is = vec![false; nx * ny];
            for t in good { is[t] = true }
            let sum: u64 = (0..nx * ny).filter(|&t| is[t]).map(|t| u64::from(hit[t])).sum();
            worst = worst.min(sum as f64 / all as f64);
            if worst < GOOD { return (false, format!("motion explains {:.0}% at frame {}", 100.0 * worst, self.p.list[q].position)) }
            let rest: Vec<bool> = (0..w * h)
                .map(|z| !is[z / w / tile * nx + z % w / tile] && get(&self.changed[q], z) && get(&over, z))
                .collect();
            left[q] = pack(&rest);
        }
        let (fw, fh) = (341.0 * self.k, 256.0 * self.k);
        // A pixel fails at a frame through its transitions in the half-open second that ends there.
        let mut most = 0;
        for end in a..=b {
            let mut rest = vec![false; w * h];
            for q in (from..=end).rev() {
                if self.p.list[q].seconds <= self.p.list[end].seconds - SECOND { break }
                if left[q].is_empty() { continue }
                for (z, r) in rest.iter_mut().enumerate() { *r |= get(&left[q], z) }
            }
            most = most.max(Sums::new(&rest, w, h).most(w, h, (fw.ceil() as usize).min(w), (fh.ceil() as usize).min(h)));
        }
        let share = 100.0 * f64::from(most) / (fw * fh);
        let ok = judged > 0 && share <= 25.0;
        if ok {
            if self.along.is_none() { self.along = Some(self.follow(tile, nx, ny)) }
            let along = self.along.as_ref().unwrap();
            if let Some(i) = (a..=b).find(|&i| !along[i]) {
                return (false, format!("the count along the motion fails at frame {}", self.p.list[i].position));
            }
        }
        (ok, format!("{judged} frames, worst {:.0}% explained, rest {share:.1}% of a WCAG field", 100.0 * worst))
    }

    /// What a note under the failure could say, from up to 16 frames spread over it.
    fn note(&mut self, a: usize, b: usize) -> String {
        let (w, h) = (self.p.width, self.p.height);
        let tile = ((TILE * self.k).round() as usize).max(8);
        let (nx, ny) = (w.div_ceil(tile), h.div_ceil(tile));
        let steady = (a..=b).filter(|&i| self.clean[i]).count();
        let from = (0..=a).find(|&i| self.p.list[i].seconds > self.p.list[a].seconds - SECOND).unwrap_or(a).max(1);
        let (mut all, mut moved, mut once) = (0u64, 0u64, 0u64);
        let mut worst = 1.0f64;
        let count = (b - from + 1).min(16);
        for s in 0..count {
            let q = from + s * (b - from) / (count - 1).max(1);
            let over = self.over[q.max(a)].clone();
            if self.motions[q].is_none() { self.motions[q] = Some(self.motion(q, tile, nx, ny)) }
            let moves = self.motions[q].as_ref().unwrap();
            let next = std::sync::atomic::AtomicUsize::new(0);
            let parts: Vec<[u64; 3]> = std::thread::scope(|s| {
                let hands: Vec<_> = (0..self.threads).map(|_| s.spawn(|| {
                    let mut sum = [0u64; 3];
                    loop {
                        let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if t >= nx * ny { return sum }
                        let (j, i) = (t / nx, t % nx);
                        let mut c = 0u64;
                        for y in j * tile..((j + 1) * tile).min(h) { for x in i * tile..((i + 1) * tile).min(w) {
                            c += u64::from(get(&self.changed[q], y * w + x) && get(&over, y * w + x));
                        } }
                        if c == 0 { continue }
                        sum[0] += c;
                        if self.explained(q, j, i, tile, moves[t], &over) {
                            sum[1] += c;
                            if self.shown_once(q, j, i, tile, moves[t]) { sum[2] += c }
                        }
                    }
                })).collect();
                hands.into_iter().map(|x| x.join().unwrap()).collect()
            });
            let here = parts.iter().fold([0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]);
            all += here[0];
            moved += here[1];
            once += here[2];
            if here[0] > 0 { worst = worst.min(here[2] as f64 / here[0] as f64) }
        }
        let share = |x: u64| 100.0 * x as f64 / all.max(1) as f64;
        format!("steady {:.0}% moved {:.0}% once {:.0}% worst {:.0}%", 100.0 * steady as f64 / (b - a + 1) as f64,
            share(moved), share(once), 100.0 * worst)
    }

    /// The count of the picture with its state carried along the motion of each tile.
    fn follow(&mut self, tile: usize, nx: usize, ny: usize) -> Vec<bool> {
        let (w, h, k) = (self.p.width, self.p.height, self.k);
        for q in 1..self.p.list.len() {
            if self.motions[q].is_none() { self.motions[q] = Some(self.motion(q, tile, nx, ny)) }
        }
        let run = |table: Option<&Vec<f32>>| -> Vec<bool> {
            let mut count = Count::new(w * h);
            // How far the picture is from the whole pixel its state sits on.
            let mut off = vec![(0f32, 0f32); w * h];
            let c = form_c();
            self.p.list.iter().enumerate().map(|(q, picture)| {
                let mut path: Option<Vec<u32>> = None;
                if let Some(moves) = &self.motions[q] {
                    if moves.iter().any(|&m| m != (0.0, 0.0)) {
                        let mut from = vec![0u32; w * h];
                        let mut next = vec![(0f32, 0f32); w * h];
                        for y in 0..h { for x in 0..w {
                            let (dy, dx) = moves[y / tile * nx + x / tile];
                            let place = |y1: f32, x1: f32| (y1.round().clamp(0.0, (h - 1) as f32) as usize) * w + x1.round().clamp(0.0, (w - 1) as f32) as usize;
                            let (y1, x1) = (y as f32 + dy, x as f32 + dx);
                            let (ey, ex) = off[place(y1, x1)];
                            let (y2, x2) = (y1 + ey, x1 + ex);
                            let z = place(y2, x2);
                            from[y * w + x] = z as u32;
                            next[y * w + x] = (y2 - y2.round(), x2 - x2.round());
                        } }
                        count.carry(&from);
                        off = next;
                        path = Some(from);
                    }
                }
                let light = picture.light.iter().map(|&l| table.map_or(f32::from(l) / 256.0, |t| t[usize::from(l)])).collect();
                let even = (q > 0 && !c).then(|| balanced(&self.codes[q], &self.codes[q - 1], path.as_deref(), w, h, k));
                let marks = count.step(picture.seconds, light, w, h, k, even.as_deref());
                if verbose() {
                    let (fw, fh) = (341.0 * k, 256.0 * k);
                    let area = marks.over.iter().filter(|&&o| o).count();
                    let most = Sums::new(&marks.over, w, h).most(w, h, (fw.ceil() as usize).min(w), (fh.ceil() as usize).min(h));
                    let mut speeds = std::collections::BTreeMap::new();
                    for m in self.motions[q].iter().flatten() { *speeds.entry(format!("{m:?}")).or_insert(0) += 1; }
                    let mut speeds: Vec<_> = speeds.into_iter().map(|(m, n)| (n, m)).collect();
                    speeds.sort_unstable();
                    eprintln!("along frame {} area {:.1}% field {:.1}% trace {} motions {:?}", picture.position,
                        100.0 * area as f64 / (w * h) as f64, 100.0 * f64::from(most) / (fw * fh), marks.gated, speeds.iter().rev().take(3).collect::<Vec<_>>());
                }
                marks.within(w, h, k)
            }).collect()
        };
        let (one, other) = std::thread::scope(|s| {
            let other = self.table.as_ref().map(|t| s.spawn(|| run(Some(t))));
            (run(None), other.map(|o| o.join().unwrap()))
        });
        match other {
            Some(other) => one.iter().zip(&other).map(|(&a, &b)| a && b).collect(),
            None => one,
        }
    }

    fn at(&self, q: usize, x: f32, y: f32) -> f32 {
        let (w, h) = (self.p.width, self.p.height);
        let x = x.clamp(0.0, (w - 1) as f32);
        let y = y.clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let g = &self.codes[q];
        let v = |x: usize, y: usize| f32::from(g[y * w + x]);
        (v(x0, y0) * (1.0 - fx) + v(x1, y0) * fx) * (1.0 - fy) + (v(x0, y1) * (1.0 - fx) + v(x1, y1) * fx) * fy
    }

    /// The displacement of every tile from the frame before, to a quarter of a pixel.
    fn motion(&self, q: usize, tile: usize, nx: usize, ny: usize) -> Vec<(f32, f32)> {
        let (w, h) = (self.p.width, self.p.height);
        let r = ((REACH * w as f64).round() as usize).max(1);
        let pad = r + MARGIN + 1;
        let (pw, ph) = (w + 2 * pad, h + 2 * pad);
        let mut before = vec![0u8; pw * ph];
        for y in 0..ph { for x in 0..pw {
            before[y * pw + x] = self.codes[q - 1][y.saturating_sub(pad).min(h - 1) * w + x.saturating_sub(pad).min(w - 1)];
        } }
        let now = &self.codes[q];
        let mut shifts: Vec<(isize, isize)> = (-(r as isize)..=r as isize).flat_map(|y| (-(r as isize)..=r as isize).map(move |x| (y, x))).collect();
        shifts.sort_by_key(|&(y, x)| (y * y + x * x, y, x));
        let next = std::sync::atomic::AtomicUsize::new(0);
        // Shifts found for other tiles only bound the search. The result is the one without them.
        let found = std::sync::Mutex::new(Vec::<(isize, isize)>::new());
        let work = |t: usize| -> (f32, f32) {
            let (j, i) = (t / nx, t % nx);
            let (y0, x0) = ((j * tile).saturating_sub(MARGIN), (i * tile).saturating_sub(MARGIN));
            let (y1, x1) = (((j + 1) * tile + MARGIN).min(h), ((i + 1) * tile + MARGIN).min(w));
            let cost = |dy: isize, dx: isize, limit: u32| -> u32 {
                let mut sum = 0u32;
                for y in y0..y1 {
                    let a = &now[y * w + x0..y * w + x1];
                    let s = ((y + pad) as isize + dy) as usize * pw + ((x0 + pad) as isize + dx) as usize;
                    let b = &before[s..s + a.len()];
                    sum += a.iter().zip(b).map(|(&a, &b)| { let d = i32::from(a) - i32::from(b); (d * d) as u32 }).sum::<u32>();
                    if sum >= limit { return u32::MAX }
                }
                sum
            };
            let still = cost(0, 0, u32::MAX);
            let area = ((y1 - y0) * (x1 - x0)) as u32;
            if still <= area { return (0.0, 0.0) }
            let mut best = (still, 0, 0);
            let seeds = found.lock().unwrap().clone();
            for &(dy, dx) in &seeds {
                let c = cost(dy, dx, best.0);
                if c < best.0 { best.0 = c + 1 }
            }
            for &(dy, dx) in &shifts {
                let c = cost(dy, dx, best.0);
                if c < best.0 { best = (c, dy, dx) }
            }
            if still <= best.0 + area { return (0.0, 0.0) }
            {
                let mut found = found.lock().unwrap();
                if !found.contains(&(best.1, best.2)) {
                    if found.len() == 6 { found.remove(0); }
                    found.push((best.1, best.2));
                }
            }
            let mut fine = (best.0 as f32, best.1 as f32, best.2 as f32);
            for sy in -3i8..=3 { for sx in -3i8..=3 {
                if sy == 0 && sx == 0 { continue }
                let (dy, dx) = (best.1 as f32 + f32::from(sy) / 4.0, best.2 as f32 + f32::from(sx) / 4.0);
                let mut sum = 0f32;
                'rows: for y in y0..y1 {
                    for x in x0..x1 {
                        let d = self.at(q - 1, x as f32 + dx, y as f32 + dy) - f32::from(now[y * w + x]);
                        sum += d * d;
                    }
                    if sum >= fine.0 { break 'rows }
                }
                if sum < fine.0 { fine = (sum, dy, dx) }
            } }
            (fine.1, fine.2)
        };
        let mut out = vec![(0.0, 0.0); nx * ny];
        let parts: Vec<Vec<(usize, (f32, f32))>> = std::thread::scope(|s| {
            let hands: Vec<_> = (0..self.threads).map(|_| s.spawn(|| {
                let mut part = Vec::new();
                loop {
                    let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if t >= nx * ny { return part }
                    part.push((t, work(t)));
                }
            })).collect();
            hands.into_iter().map(|x| x.join().unwrap()).collect()
        });
        for (t, m) in parts.into_iter().flatten() { out[t] = m }
        out
    }

    /// Whether a motion explains the tile's change at frame `q`.
    fn explained(&self, q: usize, j: usize, i: usize, tile: usize, (dy, dx): (f32, f32), over: &[u8]) -> bool {
        let (w, h) = (self.p.width, self.p.height);
        let length = dy.hypot(dx);
        if length < 0.5 { return false }
        let inside = |x: f32, y: f32| x >= 0.0 && y >= 0.0 && x <= (w - 1) as f32 && y <= (h - 1) as f32;
        let (mut seen, mut explained) = (0u32, 0u32);
        for y in j * tile..((j + 1) * tile).min(h) { for x in i * tile..((i + 1) * tile).min(w) {
            let z = y * w + x;
            if !(get(&self.changed[q], z) && get(over, z)) { continue }
            let (x1, y1) = (x as f32 + dx, y as f32 + dy);
            // What enters at the edge of the frame says nothing for or against a motion.
            if !inside(x1, y1) { continue }
            seen += 1;
            let c = f32::from(self.codes[q][z]);
            let (x2, y2) = (x1 + dx, y1 + dy);
            explained += u32::from((self.at(q - 1, x1, y1) - c).abs() <= TOLERANCE
                && (q < 2 || !inside(x2, y2) || (self.at(q - 2, x2, y2) - c).abs() <= 2.0 * TOLERANCE));
        } }
        seen > 0 && 3 * explained >= 2 * seen
    }

    /// Whether the tile's change at frame `q` is motion that neither repeats nor comes back.
    fn moves(&self, q: usize, j: usize, i: usize, tile: usize, (dy, dx): (f32, f32), over: &[u8]) -> bool {
        if !self.explained(q, j, i, tile, (dy, dx), over) { return false }
        let (w, h) = (self.p.width, self.p.height);
        let (nx, ny) = (w.div_ceil(tile), h.div_ceil(tile));
        let known = &self.known[(q * ny + j) * nx + i];
        let relaxed = std::sync::atomic::Ordering::Relaxed;
        match known.load(relaxed) {
            0 => {
                let once = self.shown_once(q, j, i, tile, (dy, dx));
                known.store(if once { 1 } else { 2 }, relaxed);
                once
            }
            verdict => verdict == 1,
        }
    }

    /// Whether the picture around the tile neither repeats along its motion nor was there before.
    fn shown_once(&self, q: usize, j: usize, i: usize, tile: usize, (dy, dx): (f32, f32)) -> bool {
        let (w, h) = (self.p.width, self.p.height);
        let length = dy.hypot(dx);
        let inside = |x: f32, y: f32| x >= 0.0 && y >= 0.0 && x <= (w - 1) as f32 && y <= (h - 1) as f32;
        let side = ((FIELD * self.k).round() as usize).max(24);
        let (fy, fx) = (side.min(h), side.min(w));
        let place = |c: usize, f: usize, n: usize| ((c * tile) as f64 + tile as f64 / 2.0 - f as f64 / 2.0).clamp(0.0, (n - f) as f64) as usize;
        let (y0, x0) = (place(j, fy, h), place(i, fx, w));
        let here: Vec<f32> = (0..fy).flat_map(|y| (0..fx).map(move |x| (x, y))).map(|(x, y)| f32::from(self.codes[q][(y0 + y) * w + x0 + x])).collect();
        let there = |b: usize, oy: f32, ox: f32| -> f32 {
            let (mut sa, mut sb, mut aa, mut bb, mut ab) = (0f64, 0f64, 0f64, 0f64, 0f64);
            for y in 0..fy { for x in 0..fx {
                let a = f64::from(here[y * fx + x]);
                let v = if oy == 0.0 && ox == 0.0 { f64::from(self.codes[b][(y0 + y) * w + x0 + x]) }
                    else { f64::from(self.at(b, (x0 + x) as f32 + ox, (y0 + y) as f32 + oy)) };
                sa += a; sb += v; aa += a * a; bb += v * v; ab += a * v;
            } }
            let n = (fy * fx) as f64;
            ((ab - sa * sb / n) / (((aa - sa * sa / n) * (bb - sb * sb / n)).max(0.0).sqrt() + 1e-6)) as f32
        };
        // Along the motion, as far as it goes in a third of a second.
        let gap = self.p.list[q].seconds - self.p.list[q - 1].seconds;
        let far = (1.0 / 3.0 / gap) as f32 + 0.5;
        let step = (0.5 / length).max(0.125);
        for way in [1.0f32, -1.0] {
            let mut low = 1f32;
            let mut s = step;
            while s <= far {
                let (oy, ox) = (way * s * dy, way * s * dx);
                if !(inside(x0 as f32 + ox, y0 as f32 + oy) && inside((x0 + fx - 1) as f32 + ox, (y0 + fy - 1) as f32 + oy)) { break }
                let r = there(q, oy, ox);
                low = low.min(r);
                if low < r / 2.0 && r > REPEATS { return false }
                s += step;
            }
        }
        // In place, as far back as the count looks.
        let mut low = 1f32;
        for b in (0..q).rev() {
            if self.p.list[b].seconds <= self.p.list[q].seconds - SECOND { break }
            let r = there(b, 0.0, 0.0);
            low = low.min(r);
            if low < r / 2.0 && r > REPEATS { return false }
        }
        true
    }
}
