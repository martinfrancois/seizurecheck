//! Measures counts for a flash that moves. Prints one JSON object per input. See run.sh and tally.py.
mod count;
mod follow;
mod grid;
mod link;
mod scenes;
use count::{Counter, Red, red_change};
use follow::{Follower, Match};
use grid::{Grid, Reducer, box_mean, integral, sum};
use link::Linker;
use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::RULE_SETS;
use seizurecheck_core::viewing_condition::ViewingCondition;
use std::collections::BTreeMap;

fn seconds(t: Timestamp) -> f64 {
    t.pts as f64 * f64::from(t.time_base.numerator()) / f64::from(t.time_base.denominator())
}

/// The largest share of the frame, of WCAG's field and of Trace's field, with their times.
#[derive(Clone, Copy, Default)]
struct Peak {
    v: [f64; 3],
    at: [f64; 3],
}
struct Lab {
    r: Reducer,
    follow: Vec<(String, Follower)>,
    still: Counter,
    region: Vec<(String, usize, Vec<Counter>)>,
    link: Vec<(String, Vec<Linker>)>,
    prev: Vec<(f64, Vec<Red>)>,
    late: Vec<(f64, Vec<i8>)>,
    peaks: BTreeMap<String, Peak>,
    first: Option<f64>,
    spans: BTreeMap<String, Vec<(f64, f64)>>,
}

fn opt(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

impl Lab {
    fn new(f: &Frame) -> Self {
        let r = Reducer::new(f);
        let n = r.gw * r.gh;
        let skip = opt("LAB_SKIP");
        let mut follow = vec![];
        if !skip.contains("nhk") {
            follow.push(("nhk".into(), Follower::new(Match::Sad, 24, false, false)));
        }
        if !skip.contains("path") {
            follow.push(("path".into(), Follower::new(Match::Corr, 24, true, true)));
        }
        let still = Counter::new(n, 20.0);
        let mut region = vec![];
        if !skip.contains("region") {
            for px in [96, 192, 288, 384] {
                let cells = px / 6 / 2;
                region.push((
                    format!("region {px}"),
                    cells,
                    vec![
                        Counter::new(n, 20.0),
                        Counter::new(n, 20.0),
                        Counter::new(n, 40.01),
                    ],
                ));
            }
        }
        let least = 0.0005 * (r.w * r.h) as f32;
        let mut link = vec![];
        for share in [0.4f32, 0.5, 0.6] {
            // Displays of ITU-R and Ofcom, NHK/JBA above 40 cd/m2, NHK/JBA above ten, red, the Trace proposal.
            link.push((
                format!("link {share}"),
                vec![
                    Linker::new(share, 20.0, 6, least),
                    Linker::new(share, 20.0, 6, least),
                    Linker::new(share, 40.01, 6, least),
                    Linker::new(share, 20.0, 10, least),
                    Linker::new(share, 0.0, 6, least),
                    Linker::new(share, 0.0, 6, least),
                ],
            ));
        }
        Self {
            r,
            follow,
            still,
            region,
            link,
            prev: vec![],
            late: vec![],
            peaks: BTreeMap::new(),
            first: None,
            spans: BTreeMap::new(),
        }
    }

    fn note(&mut self, name: &str, marks: &[bool], cap: f32, t: f64) {
        let (gw, gh, c) = (self.r.gw, self.r.gh, self.r.cell);
        let a: Vec<f32> = marks
            .iter()
            .zip(&self.r.weight)
            .map(|(&m, &w)| if m { w } else { 0.0 })
            .collect();
        let total: f64 = a.iter().map(|&v| f64::from(v)).sum();
        let mut v = [0.0; 3];
        if total > 0.0 {
            v[0] = 100.0 * total.min(f64::from(cap)) / (self.r.w * self.r.h) as f64;
            let i = integral(&a, gw, gh);
            let k = (self.r.w as f64 / 1920.0).max(self.r.h as f64 / 1080.0);
            for (s, (ww, wh)) in [(341.0, 256.0), (416.0, 416.0)].into_iter().enumerate() {
                let (cw, ch) = (
                    ((ww * k / c as f64).round() as usize).clamp(1, gw),
                    ((wh * k / c as f64).round() as usize).clamp(1, gh),
                );
                // The window in whole cells, as a share of its own field.
                let field = (ww * k * wh * k).max(1.0)
                    * ((cw * ch * c * c) as f64 / (ww * k * wh * k))
                        .min(1.0)
                        .max(0.0);
                let field = if cw == gw || ch == gh {
                    ww * k * wh * k
                } else {
                    field
                };
                let mut best = 0.0f64;
                for y in 0..=gh - ch {
                    for x in 0..=gw - cw {
                        best = best.max(sum(&i, gw, x, y, x + cw, y + ch));
                    }
                }
                v[s + 1] = 100.0 * best / field;
            }
        }
        let p = self.peaks.entry(name.into()).or_default();
        for s in 0..3 {
            if v[s] > p.v[s] {
                p.v[s] = v[s];
                p.at[s] = t;
            }
        }
        // Spans over the limits: whole frame, WCAG, Trace.
        for (s, over) in [v[0] > 25.0, v[1] > 25.0, v[2] >= 25.0]
            .into_iter()
            .enumerate()
        {
            if over {
                let l = self.spans.entry(format!("{name}|{s}")).or_default();
                match l.last_mut() {
                    Some(e) if t - e.1 < 0.25 => e.1 = t,
                    _ => l.push((t, t)),
                }
            }
        }
    }

    fn push(&mut self, f: &Frame) {
        let t = seconds(f.timestamp());
        let first = *self.first.get_or_insert(t);
        let g: Grid = self.r.reduce(f, t - first);
        let t = g.t;
        let (gw, gh) = (self.r.gw, self.r.gh);
        let red: Vec<Red> = (0..gw * gh)
            .map(|i| Red {
                red: g.red[i] >= 0.5,
                u: g.u[i],
                v: g.v[i],
                dark: g.dark[i] >= 0.5,
            })
            .collect();
        // Red changes against the pictures of the last 66 ms and the one before them.
        let keep = self.prev.partition_point(|p| p.0 < t - 0.066);
        self.prev.drain(..keep.saturating_sub(1));
        let mut dirs = vec![0i8; gw * gh];
        if let Some((_, before)) = self.prev.last() {
            for i in 0..gw * gh {
                let (b, n) = (before[i], red[i]);
                if b.red == n.red && (b.u - n.u).abs() + (b.v - n.v).abs() < 1e-6 {
                    continue;
                }
                if self.prev.iter().rev().any(|p| red_change(p.1[i], n)) && b.red != n.red {
                    dirs[i] = if n.red { 1 } else { -1 };
                }
            }
        }
        let inf = f32::MAX;
        for k in 0..self.follow.len() {
            let name = self.follow[k].0.clone();
            let m = self.follow[k].1.push(&g, &red, gw, gh);
            for (m, end) in m.iter().zip(["", "+carry"]) {
                for (m, s) in m.iter().zip(["itu", "ofcom", "nhk", "red"]) {
                    self.note(&format!("{name}{end}/{s}"), m, inf, t);
                }
            }
        }
        let mut c = vec![];
        self.still.push(&g.lum[0], t, &mut c);
        let m: Vec<bool> = c.iter().map(|&c| c > 6).collect();
        self.note("still/itu", &m, inf, t);
        for k in 0..self.region.len() {
            let (name, r) = (self.region[k].0.clone(), self.region[k].1);
            let l = [
                box_mean(&g.lum[0], gw, gh, r),
                box_mean(&g.lum[1], gw, gh, r),
            ];
            self.region[k].2[0].push(&l[0], t, &mut c);
            let a: Vec<bool> = c.iter().map(|&c| c > 6).collect();
            let ten: Vec<bool> = c.iter().map(|&c| c > 10).collect();
            self.note(&format!("{name}/itu"), &a, inf, t);
            self.region[k].2[1].push(&l[1], t, &mut c);
            let a: Vec<bool> = c.iter().map(|&c| c > 6).collect();
            self.note(&format!("{name}/ofcom"), &a, inf, t);
            self.region[k].2[2].push(&l[0], t, &mut c);
            let a: Vec<bool> = c.iter().zip(&ten).map(|(&c, &t)| c > 6 || t).collect();
            self.note(&format!("{name}/nhk"), &a, inf, t);
        }
        for k in 0..self.link.len() {
            let name = self.link[k].0.clone();
            let w = std::mem::take(&mut self.r.weight);
            let l = &mut self.link[k].1;
            let raw = l[0].dirs(&g.lum[0], t);
            let a = l[0].link(&raw, t, gw, gh, &w);
            if k == 0 || self.late.last().is_none_or(|x| x.0 < t) {
                self.late.retain(|x| t - x.0 <= 0.02);
                self.late.push((t, raw.clone()));
            }
            let gated = gate(
                &raw,
                &self.late,
                gw,
                gh,
                &w,
                self.r.w,
                self.r.h,
                self.r.cell,
            );
            let g2 = l[5].link(&gated, t, gw, gh, &w);
            let b = l[1].push(&g.lum[1], t, gw, gh, &w);
            let n = l[2].push(&g.lum[0], t, gw, gh, &w);
            let m = l[3].push(&g.lum[0], t, gw, gh, &w);
            let r = l[4].link(&dirs, t, gw, gh, &w);
            self.r.weight = w;
            self.note(&format!("{name}/itu"), &a.0, a.1, t);
            self.note(&format!("{name}/trace"), &g2.0, g2.1, t);
            self.note(&format!("{name}/ofcom"), &b.0, b.1, t);
            self.note(&format!("{name}/nhk"), &n.0, n.1, t);
            self.note(&format!("{name}/nhk"), &m.0, m.1, t);
            self.note(&format!("{name}/red"), &r.0, r.1, t);
        }
        self.prev.push((t, red));
    }

    fn json(&self, name: &str, today: &str) -> String {
        let p: Vec<String> = self
            .peaks
            .iter()
            .map(|(k, p)| {
                format!(
                    "\"{k}\":[{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}]",
                    p.v[0], p.v[1], p.v[2], p.at[0], p.at[1], p.at[2]
                )
            })
            .collect();
        let s: Vec<String> = self
            .spans
            .iter()
            .map(|(k, l)| {
                format!(
                    "\"{k}\":[{}]",
                    l.iter()
                        .take(40)
                        .map(|e| format!("[{:.2},{:.2}]", e.0, e.1))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect();
        format!(
            "{{\"name\":\"{name}\",\"today\":\"{today}\",\"peaks\":{{{}}},\"spans\":{{{}}}}}",
            p.join(","),
            s.join(",")
        )
    }
}

/// The changes inside a window of Trace's field where a quarter of the window changes the same way within 20 ms.
#[allow(clippy::too_many_arguments)]
fn gate(
    d: &[i8],
    late: &[(f64, Vec<i8>)],
    gw: usize,
    gh: usize,
    w: &[f32],
    fw: usize,
    fh: usize,
    cell: usize,
) -> Vec<i8> {
    let mut out = vec![0i8; d.len()];
    let k = (fw as f64 / 1920.0).max(fh as f64 / 1080.0);
    let side = 416.0 * k;
    let (cw, ch) = (
        ((side / cell as f64).round() as usize).clamp(1, gw),
        ((side / cell as f64).round() as usize).clamp(1, gh),
    );
    let field = if cw == gw || ch == gh {
        side * side
    } else {
        (cw * ch * cell * cell) as f64
    };
    for dir in [1i8, -1] {
        let a: Vec<f32> = (0..d.len())
            .map(|i| {
                if late.iter().any(|l| l.1[i] == dir) {
                    w[i]
                } else {
                    0.0
                }
            })
            .collect();
        if a.iter().all(|&v| v == 0.0) {
            continue;
        }
        let i = integral(&a, gw, gh);
        // Marks the windows over the limit, then keeps the cells inside one.
        let mut ok = vec![0.0f32; gw * gh];
        for y in 0..=gh - ch {
            for x in 0..=gw - cw {
                if sum(&i, gw, x, y, x + cw, y + ch) >= 0.25 * field {
                    ok[y * gw + x] = 1.0;
                }
            }
        }
        let m = integral(&ok, gw, gh);
        for y in 0..gh {
            for x in 0..gw {
                let c = y * gw + x;
                if d[c] == dir
                    && sum(
                        &m,
                        gw,
                        (x + 1).saturating_sub(cw),
                        (y + 1).saturating_sub(ch),
                        x + 1,
                        y + 1,
                    ) > 0.5
                {
                    out[c] = dir;
                }
            }
        }
    }
    out
}

/// Today's flash verdict of the six rule sets in the order of `RULE_SETS`: F or p.
fn today(frames: &[Frame]) -> String {
    let sets: Vec<_> = RULE_SETS
        .iter()
        .map(|r| {
            let mut r = *r;
            r.pattern = None;
            r
        })
        .collect();
    let options = AnalyzerOptions { threads: 4.try_into().unwrap(), ..Default::default() };
    let mut a =
        Analyzer::with_options(&sets, ViewingCondition::Default, *frames[0].format(), options)
            .unwrap();
    for f in frames {
        a.push(f).unwrap();
    }
    a.finish()
        .unwrap()
        .results
        .iter()
        .map(|r| if r.failures.is_empty() { 'p' } else { 'F' })
        .collect()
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
    Frame::new(
        format,
        Timestamp {
            pts,
            time_base: TimeBase::new(rate.1, rate.0).unwrap(),
        },
        Pixels::PackedRgb(px),
    )
    .unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "scenes" => {
            let all = scenes::all();
            for s in all
                .iter()
                .filter(|s| args.get(1).is_none_or(|a| s.name.contains(a.as_str())))
            {
                let mut lab = None;
                let mut kept = vec![];
                for f in 0..s.frames {
                    let mut px = Vec::with_capacity(s.w * s.h * 3);
                    for y in 0..s.h {
                        for x in 0..s.w {
                            px.extend((s.at)(f, x, y).map(u16::from));
                        }
                    }
                    let frame = rgb(s.w, s.h, f as i64, (30, 1), px);
                    lab.get_or_insert_with(|| Lab::new(&frame)).push(&frame);
                    kept.push(frame);
                }
                println!("{}", lab.unwrap().json(&s.name, &today(&kept)));
            }
        }
        "trace" => {
            let media = seizurecheck_testgen::TraceMedia::vendored().unwrap();
            let (part, of): (usize, usize) = (args[1].parse().unwrap(), args[2].parse().unwrap());
            for (_, test) in media.tests().enumerate().filter(|(i, t)| {
                i % of == part
                    && args
                        .get(3)
                        .is_none_or(|a| a.split(',').any(|a| t.name().contains(a)))
            }) {
                let d = media.definition(test).unwrap();
                let mut lab = None;
                for f in d.frames().unwrap() {
                    let px = match f.samples {
                        seizurecheck_testgen::Samples::Eight(s) => {
                            s.into_iter().map(u16::from).collect()
                        }
                        seizurecheck_testgen::Samples::Sixteen(s) => s,
                    };
                    let frame = rgb(
                        f.width as usize,
                        f.height as usize,
                        f.timestamp,
                        (f.time_base.denominator, f.time_base.numerator),
                        px,
                    );
                    lab.get_or_insert_with(|| Lab::new(&frame)).push(&frame);
                }
                println!(
                    "{}",
                    lab.unwrap()
                        .json(&format!("{}/{}", test.set(), test.name()), "")
                );
            }
        }
        "file" => {
            let from: f64 = opt("LAB_FROM").parse().unwrap_or(0.0);
            let to: f64 = opt("LAB_TO").parse().unwrap_or(f64::MAX);
            for path in &args[1..] {
                let name = path.rsplit('/').next().unwrap();
                let video = match seizurecheck_decode::VideoFile::open(path) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("{name}: {e}");
                        continue;
                    }
                };
                let mut lab: Option<Lab> = None;
                for f in video {
                    let f = match f {
                        Ok(f) => f,
                        Err(e) => {
                            eprintln!("{name}: {e}");
                            break;
                        }
                    };
                    let t = seconds(f.timestamp());
                    if t < from {
                        continue;
                    }
                    if t > to {
                        break;
                    }
                    lab.get_or_insert_with(|| Lab::new(&f)).push(&f);
                }
                if let Some(l) = lab {
                    let n = opt("LAB_NAME");
                    println!("{}", l.json(if n.is_empty() { name } else { &n }, ""));
                }
            }
        }
        _ => panic!("scenes, trace or file"),
    }
}
