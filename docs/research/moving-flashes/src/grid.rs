//! Frames reduced to a grid of cells: mean luminance on two displays and the red state.
use seizurecheck_core::frame::Frame;
use seizurecheck_core::photometry::{
    Photometer, PhotometricModel, PhotometryPlanes, SdrVideoDisplay,
};

/// One reduced frame.
#[derive(Clone)]
pub struct Grid {
    pub t: f64,
    /// Mean luminance in cd/m2: ITU-R's display, Ofcom's display.
    pub lum: [Vec<f32>; 2],
    /// Share of saturated red pixels.
    pub red: Vec<f32>,
    /// Mean u', v' of the pixels with light, and the share of pixels without light.
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub dark: Vec<f32>,
}

pub struct Reducer {
    pub w: usize,
    pub h: usize,
    pub cell: usize,
    pub gw: usize,
    pub gh: usize,
    /// Pixels in each cell, for areas in pixels.
    pub weight: Vec<f32>,
    meters: Vec<Photometer>,
    planes: PhotometryPlanes,
}

impl Reducer {
    pub fn new(first: &Frame) -> Self {
        let f = first.format();
        let (w, h) = (f.width as usize, f.height as usize);
        let k = (w as f64 / 1920.0).max(h as f64 / 1080.0);
        let six: f64 = std::env::var("LAB_CELL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(6.0);
        let cell = ((six * k).round() as usize).max(1);
        let (gw, gh) = (w.div_ceil(cell), h.div_ceil(cell));
        let a = PhotometricModel::for_content(f.colour.transfer, SdrVideoDisplay::Bt1886);
        let b = PhotometricModel::for_content(f.colour.transfer, SdrVideoDisplay::OfcomTable);
        let make = |m| Photometer::new(m, f.bit_depth, f.colour.range, f.colour.primaries);
        let mut meters = vec![make(a)];
        if b != a {
            meters.push(make(b));
        }
        let mut weight = vec![0.0; gw * gh];
        for y in 0..h {
            for x in 0..w {
                weight[y / cell * gw + x / cell] += 1.0;
            }
        }
        Self {
            w,
            h,
            cell,
            gw,
            gh,
            weight,
            meters,
            planes: PhotometryPlanes::default(),
        }
    }

    pub fn reduce(&mut self, frame: &Frame, t: f64) -> Grid {
        let n = self.gw * self.gh;
        let (w, c, gw) = (self.w, self.cell, self.gw);
        let mut out = Grid {
            t,
            lum: [vec![0.0; n], vec![]],
            red: vec![0.0; n],
            u: vec![0.0; n],
            v: vec![0.0; n],
            dark: vec![0.0; n],
        };
        for (d, m) in self.meters.iter().enumerate() {
            m.measure_frame(frame, &mut self.planes)
                .expect("the format of the first frame");
            let mut sum = vec![0u64; n];
            for (i, &l) in self.planes.luminance().iter().enumerate() {
                sum[i / w / c * gw + i % w / c] += u64::from(l);
            }
            out.lum[d] = sum
                .iter()
                .zip(&self.weight)
                .map(|(&s, &k)| (s as f64 / 65536.0 / f64::from(k)) as f32)
                .collect();
            if d == 0 {
                for (i, (&r, ch)) in self
                    .planes
                    .saturated_red()
                    .iter()
                    .zip(self.planes.chromaticity())
                    .enumerate()
                {
                    let g = i / w / c * gw + i % w / c;
                    if r {
                        out.red[g] += 1.0;
                    }
                    match ch {
                        Some(ch) => {
                            out.u[g] += ch.u as f32 / 65536.0;
                            out.v[g] += ch.v as f32 / 65536.0;
                        }
                        None => out.dark[g] += 1.0,
                    }
                }
                for g in 0..n {
                    let lit = (self.weight[g] - out.dark[g]).max(1.0);
                    out.u[g] /= lit;
                    out.v[g] /= lit;
                    out.red[g] /= self.weight[g];
                    out.dark[g] /= self.weight[g];
                }
            }
        }
        if self.meters.len() == 1 {
            out.lum[1] = out.lum[0].clone();
        }
        out
    }
}

/// Means of boxes of `2r+1` cells a side, cut at the frame's edge.
pub fn box_mean(a: &[f32], gw: usize, gh: usize, r: usize) -> Vec<f32> {
    if r == 0 {
        return a.to_vec();
    }
    let i = integral(a, gw, gh);
    let mut o = vec![0.0; gw * gh];
    for y in 0..gh {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(gh));
        for x in 0..gw {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(gw));
            o[y * gw + x] = (sum(&i, gw, x0, y0, x1, y1) / ((y1 - y0) * (x1 - x0)) as f64) as f32;
        }
    }
    o
}
pub fn integral(a: &[f32], gw: usize, gh: usize) -> Vec<f64> {
    let s = gw + 1;
    let mut i = vec![0.0f64; s * (gh + 1)];
    for y in 0..gh {
        let mut row = 0.0;
        for x in 0..gw {
            row += f64::from(a[y * gw + x]);
            i[(y + 1) * s + x + 1] = i[y * s + x + 1] + row;
        }
    }
    i
}
pub fn sum(i: &[f64], gw: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> f64 {
    let s = gw + 1;
    i[y1 * s + x1] - i[y0 * s + x1] - i[y1 * s + x0] + i[y0 * s + x0]
}
