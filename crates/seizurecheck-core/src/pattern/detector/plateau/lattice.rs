//! Strict bounds on the pitch of equally spaced boundaries sampled on an integer line.
#![deny(clippy::float_arithmetic)]

use core::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slope {
    rise: u64,
    steps: u64,
}

impl Slope {
    fn between(edges: &[u32], i: usize, j: usize, offset: i8) -> Self {
        let distance = u64::from(edges[j] - edges[i]);
        Self {
            rise: distance
                .checked_add_signed(i64::from(offset))
                .expect("distinct increasing edges"),
            steps: u64::try_from(j - i).expect("a line fits in a frame dimension"),
        }
    }

    fn cmp(self, other: Self) -> Ordering {
        // Each distance is at most a u32 frame dimension plus one, and each edge count
        // at most a u32 frame dimension. Their product fits in u64.
        (self.rise * other.steps).cmp(&(other.rise * self.steps))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pitch {
    lower: Slope,
    upper: Slope,
}

impl Pitch {
    fn between(edges: &[u32], i: usize, j: usize) -> Self {
        Self {
            lower: Slope::between(edges, i, j, -1),
            upper: Slope::between(edges, i, j, 1),
        }
    }

    pub(super) fn intersection(self, other: Self) -> Option<Self> {
        let lower = if self.lower.cmp(other.lower).is_lt() {
            other.lower
        } else {
            self.lower
        };
        let upper = if self.upper.cmp(other.upper).is_gt() {
            other.upper
        } else {
            self.upper
        };
        lower.cmp(upper).is_lt().then_some(Self { lower, upper })
    }
}

/// The vertices of the lower hull give the largest lower bound. The upper hull
/// gives the smallest upper bound. Both are ordered by physical stripe index.
#[derive(Clone, Default)]
pub(super) struct Fit {
    lower: Vec<usize>,
    upper: Vec<usize>,
}

impl Fit {
    /// Returns the longest feasible prefix and its open pitch interval.
    pub(super) fn prefix(&mut self, edges: &[u32]) -> (usize, Pitch) {
        let gap = edges[1] - edges[0];
        let uniform = edges.windows(2).take_while(|e| e[1] - e[0] == gap).count() + 1;
        let mut pitch = Pitch::between(edges, 0, uniform - 1);
        if uniform == edges.len() {
            return (uniform, pitch);
        }
        // Collinear interior vertices cannot supply a tighter bound.
        for hull in [&mut self.lower, &mut self.upper] {
            hull.clear();
            hull.extend([0, uniform - 1]);
        }
        for j in uniform..edges.len() {
            let next = Pitch {
                lower: tangent(edges, &self.lower, j, -1),
                upper: tangent(edges, &self.upper, j, 1),
            };
            let Some(narrowed) = pitch.intersection(next) else {
                return (j, pitch);
            };
            pitch = narrowed;
            extend_hull(edges, &mut self.lower, j, Ordering::Less);
            extend_hull(edges, &mut self.upper, j, Ordering::Greater);
        }
        (edges.len(), pitch)
    }
}

/// Slopes from consecutive hull vertices to the new point increase then decrease
/// on the lower hull, and decrease then increase on the upper hull.
fn tangent(edges: &[u32], hull: &[usize], j: usize, offset: i8) -> Slope {
    let (mut lo, mut hi) = (0, hull.len() - 1);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let a = Slope::between(edges, hull[mid], j, offset);
        let b = Slope::between(edges, hull[mid + 1], j, offset);
        let pass = if offset < 0 {
            !a.cmp(b).is_gt()
        } else {
            !a.cmp(b).is_lt()
        };
        if pass { lo = mid + 1 } else { hi = mid }
    }
    Slope::between(edges, hull[lo], j, offset)
}

fn extend_hull(edges: &[u32], hull: &mut Vec<usize>, j: usize, order: Ordering) {
    while let [.., a, b] = hull[..] {
        if Slope::between(edges, a, b, 0).cmp(Slope::between(edges, b, j, 0)) == order {
            break;
        }
        hull.pop();
    }
    hull.push(j);
}

#[cfg(test)]
mod tests {
    use super::{Fit, Pitch};
    #[test]
    fn touching_pitch_bounds_end_the_run() {
        // The first gap admits (3,5). The next admits (5,7), which shares no pitch.
        let (length, pitch) = Fit::default().prefix(&[1, 5, 11, 15]);
        assert_eq!(length, 2);
        assert_eq!((pitch.lower.rise, pitch.lower.steps), (3, 1));
        assert_eq!((pitch.upper.rise, pitch.upper.steps), (5, 1));

        // Two gaps of 4 and 5 admit (4,5). End-to-end distance is nine.
        let (length, pitch) = Fit::default().prefix(&[7, 11, 16]);
        assert_eq!(length, 3);
        assert_eq!(pitch.lower.rise, 4 * pitch.lower.steps);
        assert_eq!(pitch.upper.rise, 5 * pitch.upper.steps);
    }

    #[test]
    fn hulls_match_every_pair_of_sampled_edges() {
        let mut fit = Fit::default();
        for widths in 0..15_625_u32 {
            let mut code = widths;
            let mut edges = vec![0];
            for _ in 0..6 {
                edges.push(edges.last().unwrap() + 1 + code % 5);
                code /= 5;
            }
            let mut expected = Pitch::between(&edges, 0, 1);
            let mut length = 2;
            'prefix: for j in 2..edges.len() {
                let mut next = expected;
                for i in 0..j {
                    let Some(both) = next.intersection(Pitch::between(&edges, i, j)) else {
                        break 'prefix;
                    };
                    next = both;
                }
                expected = next;
                length += 1;
            }
            let (found, actual) = fit.prefix(&edges);
            assert_eq!(found, length, "{edges:?}");
            assert!(
                actual.lower.cmp(expected.lower).is_eq()
                    && actual.upper.cmp(expected.upper).is_eq(),
                "{edges:?}"
            );
        }
    }
}
