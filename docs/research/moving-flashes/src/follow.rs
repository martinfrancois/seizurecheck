//! Movement from frame to frame by block matching, and counting along it.
use crate::count::{Red, red_change, runs};
use crate::grid::{Grid, box_mean, integral, sum};

pub const B: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub enum Match {
    /// Sum of absolute differences with each block's mean taken off, as JP2007193192A describes.
    Sad,
    /// Normalised correlation, which a change of brightness or contrast leaves alone.
    Corr,
}

/// Per block of the newer frame: the movement (dy, dx) from the older frame's place, if the block shows one.
pub type Field = Vec<Option<(f32, f32)>>;

pub fn field(
    c: &[f32],
    p: &[f32],
    gw: usize,
    gh: usize,
    range: i32,
    how: Match,
    fill: bool,
) -> Field {
    let (bw, bh) = (gw.div_ceil(B), gh.div_ceil(B));
    let mut out: Field = vec![None; bw * bh];
    let same = c == p;
    // Shifts from the shortest on, so that a tie takes the shortest.
    let mut shifts: Vec<(i32, i32)> = (-range..=range)
        .flat_map(|y| (-range..=range).map(move |x| (y, x)))
        .collect();
    shifts.sort_by_key(|&(y, x)| (y * y + x * x, y, x));
    let ip = integral(p, gw, gh);
    let threads: usize = std::env::var("LAB_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4);
    let (shifts, ip) = (&shifts, &ip);
    std::thread::scope(|scope| {
        for (part, out) in out.chunks_mut(bw * bh.div_ceil(threads)).enumerate() {
            scope.spawn(move || {
                let first = part * bh.div_ceil(threads);
                for by in first..first + out.len() / bw {
                    for bx in 0..bw {
                        let (y0, x0) = (by * B, bx * B);
                        let (y1, x1) = ((y0 + B).min(gh), (x0 + B).min(gw));
                        let n = ((y1 - y0) * (x1 - x0)) as f32;
                        let w = x1 - x0;
                        let mut z = [0.0f32; B * B];
                        let mut mean = 0.0;
                        for y in y0..y1 {
                            for x in x0..x1 {
                                mean += c[y * gw + x];
                            }
                        }
                        mean /= n;
                        let (mut vc, mut dev) = (0.0f32, 0.0f32);
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let d = c[y * gw + x] - mean;
                                z[(y - y0) * B + x - x0] = d;
                                vc += d * d;
                                dev += d.abs();
                            }
                        }
                        if dev / n < 0.5 {
                            continue;
                        } // nothing to match
                        if same {
                            out[(by - first) * bw + bx] = Some((0.0, 0.0));
                            continue;
                        }
                        let (mut best, mut at) = (f32::INFINITY, None);
                        for &(dy, dx) in shifts {
                            let (sy, sx) = (y0 as i32 + dy, x0 as i32 + dx);
                            if sy < 0
                                || sx < 0
                                || sy as usize + (y1 - y0) > gh
                                || sx as usize + w > gw
                            {
                                continue;
                            }
                            let (sy, sx) = (sy as usize, sx as usize);
                            let m =
                                (sum(ip, gw, sx, sy, sx + w, sy + y1 - y0) / f64::from(n)) as f32;
                            let cost = match how {
                                Match::Sad => {
                                    let mut s = 0.0f32;
                                    for y in 0..y1 - y0 {
                                        let row = &p[(sy + y) * gw + sx..][..w];
                                        for x in 0..w {
                                            s += (z[y * B + x] - (row[x] - m)).abs();
                                        }
                                    }
                                    s / n
                                }
                                Match::Corr => {
                                    let (mut cr, mut vp) = (0.0f32, 0.0f32);
                                    for y in 0..y1 - y0 {
                                        let row = &p[(sy + y) * gw + sx..][..w];
                                        for x in 0..w {
                                            let d = row[x] - m;
                                            cr += z[y * B + x] * d;
                                            vp += d * d;
                                        }
                                    }
                                    if vp / n < 0.25 {
                                        continue;
                                    }
                                    let r = cr / (vc * vp).sqrt();
                                    1.0 - r.max(-0.95 * r)
                                }
                            };
                            if cost < best - 1e-3 {
                                best = cost;
                                at = Some((dy as f32, dx as f32));
                            }
                        }
                        if how == Match::Corr && best > 0.2 {
                            at = None;
                        }
                        out[(by - first) * bw + bx] = at;
                    }
                }
            });
        }
    });
    if fill {
        spread(c, gw, gh, &mut out);
    }
    out
}

/// Gives each block without a movement of its own that of the nearest block of like brightness that has one.
fn spread(c: &[f32], gw: usize, gh: usize, f: &mut Field) {
    let (bw, bh) = (gw.div_ceil(B), gh.div_ceil(B));
    // The brightness in the middle of a block, and of a block with an edge its brightest and darkest part.
    let range = |i: usize| {
        let (y0, x0) = (i / bw * B, i % bw * B);
        let (mut lo, mut hi) = (f32::MAX, 0.0f32);
        for y in y0..(y0 + B).min(gh) {
            for x in x0..(x0 + B).min(gw) {
                let l = c[y * gw + x];
                lo = lo.min(l);
                hi = hi.max(l);
            }
        }
        (lo, hi)
    };
    let r: Vec<_> = (0..bw * bh).map(range).collect();
    let mut edge: Vec<usize> = (0..f.len()).filter(|&i| f[i].is_some()).collect();
    while !edge.is_empty() {
        let mut next = vec![];
        for i in edge {
            let (y, x) = (i / bw, i % bw);
            for (ny, nx) in [
                (y.wrapping_sub(1), x),
                (y + 1, x),
                (y, x.wrapping_sub(1)),
                (y, x + 1),
            ] {
                if ny >= bh || nx >= bw {
                    continue;
                }
                let j = ny * bw + nx;
                // Alike: the ranges of brightness touch, and the light side spreads before the dark one matters.
                if f[j].is_none() && r[j].0 <= r[i].1 + 2.0 && r[j].1 >= r[i].0 - 2.0 {
                    f[j] = f[i];
                    next.push(j);
                }
            }
        }
        edge = next;
    }
}

pub struct Follower {
    pub how: Match,
    pub range: i32,
    pub fill: bool,
    pub carry: bool,
    pub ring: Vec<(Vec<f32>, [Vec<f32>; 2], Vec<Red>, f64, Field)>,
}

impl Follower {
    pub fn new(how: Match, range: i32, fill: bool, carry: bool) -> Self {
        Self {
            how,
            range,
            fill,
            carry,
            ring: vec![],
        }
    }
    /// Marks the cells over the limit: per display more than 6 runs of 20 cd/m2, more than 6 of 40 or
    /// more than 10 of 20 (NHK/JBA), and more than 6 red changes.
    /// The second set of marks also keeps the last movement where no block matches.
    pub fn push(&mut self, g: &Grid, red: &[Red], gw: usize, gh: usize) -> Vec<[Vec<bool>; 4]> {
        let f = match self.ring.last() {
            Some(p) => field(&g.lum[0], &p.0, gw, gh, self.range, self.how, self.fill),
            None => vec![],
        };
        let smooth = [
            box_mean(&g.lum[0], gw, gh, 1),
            box_mean(&g.lum[1], gw, gh, 1),
        ];
        self.ring
            .push((g.lum[0].clone(), smooth, red.to_vec(), g.t, f));
        // A change under way when the second starts belongs before it, so the history reaches back further.
        let keep = self.ring.partition_point(|r| r.3 <= g.t - 1.2 + 1e-9);
        self.ring.drain(..keep.saturating_sub(1));
        let n = self.ring.len();
        let from = self.ring.partition_point(|r| r.3 <= g.t - 1.0 + 1e-9);
        let bw = gw.div_ceil(B);
        let out = [
            vec![false; gw * gh],
            vec![false; gw * gh],
            vec![false; gw * gh],
            vec![false; gw * gh],
        ];
        if n < 8 {
            return if self.carry {
                vec![out.clone(), out]
            } else {
                vec![out]
            };
        }
        let mut all = vec![];
        for carry in [false, true] {
            if carry && !self.carry {
                break;
            }
            let mut out = out.clone();
            let (mut a, mut b, mut r) = (vec![0.0f32; n], vec![0.0f32; n], vec![red[0]; n]);
            for y in (0..gh).step_by(2) {
                for x in (0..gw).step_by(2) {
                    let (mut py, mut px) = (y as f32, x as f32);
                    let mut last = (0.0, 0.0);
                    for k in (0..n).rev() {
                        let (iy, ix) = (py.round() as usize, px.round() as usize);
                        let i = iy * gw + ix;
                        a[k] = self.ring[k].1[0][i];
                        b[k] = self.ring[k].1[1][i];
                        r[k] = self.ring[k].2[i];
                        if k == 0 {
                            break;
                        }
                        let v = self.ring[k].4[iy / B * bw + ix / B];
                        let v = match v {
                            Some(v) => {
                                last = v;
                                v
                            }
                            None if carry => last,
                            None => (0.0, 0.0),
                        };
                        py = (py + v.0).clamp(0.0, gh as f32 - 1.0);
                        px = (px + v.1).clamp(0.0, gw as f32 - 1.0);
                    }
                    let marks = [
                        runs(&a, 20.0, from) > 6,
                        runs(&b, 20.0, from) > 6,
                        runs(&a, 40.01, from) > 6 || runs(&a, 20.0, from) > 10,
                        r.windows(2)
                            .enumerate()
                            .filter(|(i, w)| i + 1 >= from && red_change(w[0], w[1]))
                            .count()
                            > 6,
                    ];
                    for (o, m) in out.iter_mut().zip(marks) {
                        if m {
                            for yy in y..(y + 2).min(gh) {
                                for xx in x..(x + 2).min(gw) {
                                    o[yy * gw + xx] = true;
                                }
                            }
                        }
                    }
                }
            }
            all.push(out);
        }
        all
    }
}
