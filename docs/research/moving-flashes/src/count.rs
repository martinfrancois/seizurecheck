//! Counting changes of one luminance history between turning points.

/// Whether the two luminances differ by the critical difference of SDR content.
pub fn critical(a: f32, b: f32, need: f32) -> bool {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    lo < 160.0 && hi - lo >= need
}

/// One place's turning points: extremes since the last counted change and the direction of it.
#[derive(Clone, Copy)]
pub struct Turning {
    lo: f32,
    hi: f32,
    dir: i8,
}
impl Turning {
    pub fn new(l: f32) -> Self {
        Self {
            lo: l,
            hi: l,
            dir: 0,
        }
    }
    /// The direction of a change that reaches the critical difference at this sample, new or going on.
    pub fn step(&mut self, l: f32, need: f32) -> i8 {
        // `new` is true once per run: a run going on moves the extreme and is not returned.
        match self.dir {
            1 => {
                if l > self.hi {
                    self.hi = l;
                    self.lo = l;
                    return 0;
                }
                self.lo = self.lo.min(l);
                if critical(l, self.hi, need) {
                    self.dir = -1;
                    self.hi = l;
                    self.lo = l;
                    return -1;
                }
            }
            -1 => {
                if l < self.lo {
                    self.lo = l;
                    self.hi = l;
                    return 0;
                }
                self.hi = self.hi.max(l);
                if critical(self.lo, l, need) {
                    self.dir = 1;
                    self.lo = l;
                    self.hi = l;
                    return 1;
                }
            }
            _ => {
                self.lo = self.lo.min(l);
                self.hi = self.hi.max(l);
                if l > self.lo && critical(self.lo, l, need) {
                    self.dir = 1;
                    self.hi = l;
                    self.lo = l;
                    return 1;
                }
                if l < self.hi && critical(l, self.hi, need) {
                    self.dir = -1;
                    self.hi = l;
                    self.lo = l;
                    return -1;
                }
            }
        }
        0
    }
}

/// Counts per place over the last second, one luminance plane a frame.
pub struct Counter {
    need: f32,
    state: Vec<Turning>,
    times: Vec<[f64; 11]>,
    started: bool,
}
impl Counter {
    pub fn new(n: usize, need: f32) -> Self {
        Self {
            need,
            state: vec![Turning::new(0.0); n],
            times: vec![[-9.0; 11]; n],
            started: false,
        }
    }
    /// Runs in the last second of each place, at most 11.
    pub fn push(&mut self, l: &[f32], t: f64, counts: &mut Vec<u8>) {
        counts.clear();
        if !self.started {
            for (s, &l) in self.state.iter_mut().zip(l) {
                *s = Turning::new(l);
            }
            self.started = true;
        }
        for i in 0..l.len() {
            if self.state[i].step(l[i], self.need) != 0 {
                self.times[i].rotate_right(1);
                self.times[i][0] = t;
            }
            counts.push(
                self.times[i]
                    .iter()
                    .take_while(|&&x| x > t - 1.0 + 1e-9)
                    .count() as u8,
            );
        }
    }
}

/// Runs that a history starts at sample `from` or later, oldest sample first.
pub fn runs(h: &[f32], need: f32, from: usize) -> u8 {
    let mut s = Turning::new(h[0]);
    (1..h.len())
        .filter(|&i| s.step(h[i], need) != 0 && i >= from)
        .count()
        .min(255) as u8
}

/// The state of a cell for red changes: saturated red or not, u', v', without light.
#[derive(Clone, Copy)]
pub struct Red {
    pub red: bool,
    pub u: f32,
    pub v: f32,
    pub dark: bool,
}
pub fn red_change(a: Red, b: Red) -> bool {
    a.red != b.red && (a.dark || b.dark || (a.u - b.u).hypot(a.v - b.v) > 0.2)
}
