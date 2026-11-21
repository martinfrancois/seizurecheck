//! Refine a proposed square lattice against the boundary samples. The search
//! chooses a proposal. Only a common radius separating every pixel accepts it.

use super::{Basis, Rectangle, centre};

const SCALE: i64 = 32_768;
type Parameters = [i64; 4];

#[derive(Clone, Copy)]
struct Sample {
    x: i64,
    y: i64,
    ink: bool,
}

fn distance(period: i64, [a, b, u, v]: Parameters, sample: Sample) -> i64 {
    let wrap = |x: i64| (x + period / 2).rem_euclid(period) - period / 2;
    wrap(a * sample.x + b * sample.y - u).pow(2) + wrap(a * sample.y - b * sample.x - v).pow(2)
}

fn range(period: i64, point: Parameters, samples: impl Iterator<Item = Sample>) -> (i64, i64) {
    let mut inside = 0;
    let mut outside = i64::MAX;
    for s in samples {
        let squared = distance(period, point, s);
        if s.ink {
            inside = inside.max(squared);
        } else {
            outside = outside.min(squared);
        }
    }
    (inside, outside)
}

pub(super) fn verify(rect: &Rectangle, basis: Basis, x0: i64, y0: i64) -> Option<Basis> {
    let high = Basis {
        a: basis.a * SCALE,
        b: basis.b * SCALE,
        period: basis.period * SCALE,
    };
    let width = i64::try_from(rect.width).expect("a frame width");
    let height = i64::try_from(rect.pixels.len() / rect.width).expect("a frame height");
    let (mx, my) = (width / 2, height / 2);
    let samples = || {
        rect.pixels
            .chunks_exact(rect.width)
            .enumerate()
            .flat_map(move |(y, row)| {
                let y = i64::try_from(y).expect("a frame height") - my;
                row.iter().enumerate().map(move |(x, &level)| Sample {
                    x: i64::try_from(x).expect("a frame width") - mx,
                    y,
                    ink: level != rect.background,
                })
            })
    };
    let (u, v) = centre(
        samples()
            .filter(|s| s.ink)
            .map(|s| high.at(s.x + mx - x0, s.y + my - y0)),
    )?;
    let (du, dv) = high.at(x0 - mx, y0 - my);
    let seed = [high.a, high.b, u + du, v + dv];
    let period = high.period;
    let (inside, outside) = range(period, seed, samples());
    let fits = |inside, outside| inside < outside && inside < period * period / 9;
    if fits(inside, outside) {
        return Some(high);
    }
    if inside - outside > period * period / 20 {
        return None;
    }
    let middle = inside.midpoint(outside);
    let span = (3 * (inside - outside).abs()).max(period * period / 500);
    let boundary: Vec<_> = samples()
        .filter(|&s| (distance(period, seed, s) - middle).abs() < span)
        .collect();
    let fitted = minimize(seed, |params| {
        // The coarse proposal already places the boundary close to one radius.
        // Limit refinements to its neighbourhood, including on very large frames.
        if (params[0] - seed[0]).abs() > SCALE * 8
            || (params[1] - seed[1]).abs() > SCALE * 8
            || (params[2] - seed[2]).abs() > period / 8
            || (params[3] - seed[3]).abs() > period / 8
        {
            return i64::MAX;
        }
        let (inner, outer) = range(period, params, boundary.iter().copied());
        inner - outer
    })?;
    let (inside, outside) = range(period, fitted, samples());
    fits(inside, outside).then_some(Basis {
        a: fitted[0],
        b: fitted[1],
        period,
    })
}

/// A bounded Nelder–Mead search of the two basis coefficients and two phase
/// coordinates. A change in either basis coefficient adjusts both lattice axes.
fn minimize(seed: Parameters, score: impl Fn(Parameters) -> i64) -> Option<Parameters> {
    let trial = |p| (score(p), p);
    let mut vertices = core::array::from_fn::<_, 5, _>(|i| {
        let mut p = seed;
        if i < 4 {
            p[i] += if i < 2 { SCALE } else { 32 * SCALE };
        }
        trial(p)
    });
    for _ in 0..256 {
        vertices.sort_unstable();
        let (best, worst) = (vertices[0], vertices[4]);
        if best.0 < 0 {
            return Some(best.1);
        }
        let centroid: Parameters =
            core::array::from_fn(|j| vertices[..4].iter().map(|t| t.1[j]).sum::<i64>() / 4);
        let point = |num, den| {
            trial(core::array::from_fn(|j| {
                centroid[j] + (centroid[j] - worst.1[j]) * num / den
            }))
        };
        let reflect = point(1, 1);
        if reflect.0 < best.0 {
            vertices[4] = reflect.min(point(2, 1));
        } else if reflect.0 < vertices[3].0 {
            vertices[4] = reflect;
        } else {
            let contract = point(if reflect.0 < worst.0 { 1 } else { -1 }, 2);
            if contract.0 < reflect.0.min(worst.0) {
                vertices[4] = contract;
            } else {
                for v in &mut vertices[1..] {
                    *v = trial(core::array::from_fn(|j| best.1[j].midpoint(v.1[j])));
                }
            }
        }
    }
    None
}
