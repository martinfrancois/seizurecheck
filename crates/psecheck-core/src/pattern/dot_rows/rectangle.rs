//! A stationary rectangle whose two luminance levels agree with one square lattice of disks.
//! Pitch and phase proposals come from the samples. Every pixel must separate at one radius.
//! Counting beyond the verified cells joins panels across gaps. See
//! `docs/adr/0285-measure-rows-inside-a-held-dot-rectangle.md`.

mod fit;

use super::{Band, PERIOD_UNITS, Patch, SIDE};
use crate::rule_set::CriticalDifference;

/// Units in a pixel for proposing a square lattice. A proposal that disagrees at one
/// sample supplies no measurement, regardless of the precision of the search.
const UNIT: i64 = 1024;

#[derive(Clone, Copy, Debug)]
struct Basis {
    a: i64,
    b: i64,
    period: i64,
}

impl Basis {
    fn at(self, x: i64, y: i64) -> (i64, i64) {
        let wrap = |v: i64| (v + self.period / 2).rem_euclid(self.period) - self.period / 2;
        (wrap(self.a * x + self.b * y), wrap(self.a * y - self.b * x))
    }

    fn distance(self, (u, v): (i64, i64), (cu, cv): (i64, i64)) -> i64 {
        let wrap = |v: i64| (v + self.period / 2).rem_euclid(self.period) - self.period / 2;
        wrap(u - cu).pow(2) + wrap(v - cv).pow(2)
    }
}

fn nearest_root(square: i64) -> i64 {
    let root = square.isqrt();
    root + i64::from(square - root * root > root)
}

fn centre(points: impl Iterator<Item = (i64, i64)>) -> Option<(i64, i64)> {
    let mut bounds = None;
    for (u, v) in points {
        let (l, t, r, b) = bounds.get_or_insert((u, v, u, v));
        *l = (*l).min(u);
        *r = (*r).max(u);
        *t = (*t).min(v);
        *b = (*b).max(v);
    }
    bounds.map(|(l, t, r, b)| ((l + r).div_euclid(2), (t + b).div_euclid(2)))
}

/// Samples of one verified panel, used only while measuring its rows.
#[derive(Debug)]
pub(in crate::pattern) struct Rectangle {
    pub(in crate::pattern) left: usize,
    pub(in crate::pattern) top: usize,
    pub(in crate::pattern) width: usize,
    pub(in crate::pattern) pixels: Vec<u32>,
    background: u32,
}

impl Rectangle {
    pub(in crate::pattern) fn find(
        frame: &[u32],
        width: usize,
        critical: CriticalDifference,
        band: &Band,
    ) -> Option<Self> {
        let height = frame.len() / width;
        if width < SIDE || height < SIDE {
            return None;
        }
        // An enclosed panel has a plain border. Most pictures fail on these samples.
        let background = frame[0];
        if [
            width - 1,
            (height - 1) * width,
            frame.len() - 1,
            width / 2,
            frame.len() - width / 2 - 1,
        ]
        .into_iter()
        .any(|at| frame[at] != background)
        {
            return None;
        }
        let middle = Patch::read(frame, width, (width - SIDE) / 2, (height - SIDE) / 2)?;
        if middle.background != background
            || !critical.is_reached(
                background.min(middle.foreground),
                background.max(middle.foreground),
            )
        {
            return None;
        }
        let (dx, dy) = middle.pitch()?;
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        for (i, &sample) in frame.iter().enumerate() {
            if sample != background {
                if sample != middle.foreground {
                    return None;
                }
                left = left.min(i % width);
                right = right.max(i % width + 1);
                top = top.min(i / width);
                bottom = bottom.max(i / width + 1);
            }
        }
        if left == 0 || top == 0 || right == width || bottom == height {
            return None;
        }
        let length = nearest_root(i64::from(dx * dx + dy * dy));
        let (w, h) = (right.checked_sub(left)?, bottom.checked_sub(top)?);
        if w < SIDE || h < SIDE {
            return None;
        }
        let pixels = frame[top * width..]
            .chunks_exact(width)
            .take(h)
            .flat_map(|row| row[left..left + w].iter().copied())
            .collect();
        let rect = Self {
            left,
            top,
            width: w,
            pixels,
            background,
        };
        let basis = rect.verify(i64::from(dx), i64::from(dy), length)?;
        // Every cell that reaches the scan and all four of its disks lie inside
        // the verified samples. The longest reach is a cell diagonal plus a radius.
        let norm = (basis.a * basis.a + basis.b * basis.b).isqrt();
        let norm_ceiling = norm + i64::from(norm * norm < basis.a * basis.a + basis.b * basis.b);
        let numerator = u128::from(basis.period.unsigned_abs()) * u128::from(PERIOD_UNITS);
        if numerator < u128::from(band.finest) * u128::from(norm_ceiling.unsigned_abs())
            || numerator > u128::from(band.coarsest) * u128::from(norm.unsigned_abs())
        {
            return None;
        }
        let inset = usize::try_from((7 * basis.period + 4 * norm - 1) / (4 * norm)).ok()?;
        let width = w.checked_sub(2 * inset)?;
        let height = h.checked_sub(2 * inset)?;
        if width < SIDE || height < SIDE {
            return None;
        }
        let pixels = rect
            .pixels
            .chunks_exact(w)
            .skip(inset)
            .take(height)
            .flat_map(|row| row[inset..inset + width].iter().copied())
            .collect();
        Some(Self {
            left: left + inset,
            top: top + inset,
            width,
            pixels,
            background,
        })
    }

    fn verify(&self, dx: i64, dy: i64, length: i64) -> Option<Basis> {
        let height = self.pixels.len() / self.width;
        let mut samples = Vec::new();
        // Spread the proposals over both dimensions. Only the subsequent full scan decides.
        let position = |n, size: usize| (size - 1) / 16 * n + (size - 1) % 16 * n / 16;
        for row in 0..=16 {
            for col in 0..=16 {
                let (x, y) = (position(col, self.width), position(row, height));
                samples.push((
                    i64::try_from(x).expect("frame width fits i64"),
                    i64::try_from(y).expect("frame height fits i64"),
                    self.pixels[y * self.width + x] != self.background,
                ));
            }
        }
        let &(x0, y0, _) = samples.iter().find(|p| p.2)?;
        if samples.iter().all(|p| p.2) {
            return None;
        }
        let mut best = None;
        for quarter_pitch in (4 * (length - 1).max(2))..=4 * (length + 1) {
            let period = quarter_pitch * UNIT / 4;
            for b in ((dy - 1) * UNIT * UNIT / period - 1).max(-UNIT)
                ..=((dy + 1) * UNIT * UNIT / period + 1).min(UNIT)
            {
                let a = nearest_root(UNIT * UNIT - b * b);
                if (a * period - dx * UNIT * UNIT).abs() > UNIT * UNIT {
                    continue;
                }
                let basis = Basis { a, b, period };
                let points = || {
                    samples
                        .iter()
                        .map(|&(x, y, on)| (basis.at(x - x0, y - y0), on))
                };
                let Some(c) = centre(points().filter_map(|(uv, on)| on.then_some(uv))) else {
                    continue;
                };
                let (mut inner, mut outer) = (0, i64::MAX);
                for (uv, on) in points() {
                    let d = basis.distance(uv, c);
                    if on {
                        inner = inner.max(d);
                    } else {
                        outer = outer.min(d);
                    }
                }
                let score = inner - outer;
                if best.is_none_or(|(old, _)| score < old) {
                    best = Some((score, basis));
                }
            }
        }
        let (_, basis) = best?;
        fit::verify(self, basis, x0, y0)
    }
}
